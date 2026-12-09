//! ENTWURF IN 3D ALS RUST-FENSTER – vorher src/editor/design3d.ts (gleiche Kennungen, Klassen und Texte).
//!
//! Dieselbe Zeichnung, derselbe Editor – nur schräg betrachtet: Die Maus wird auf die Material-Oberseite (Z = 0) gerechnet
//! und an die normale Maus-Logik des Editors weitergegeben. Deshalb gehen alle Werkzeuge auch hier: zeichnen, auswählen,
//! verschieben, Griffe, Fang, Maße, Punkte. Die Zeichnung liegt als durchsichtiges Bild auf der Oberseite, darunter steht das
//! Material: beim Fräsen mit dem echten Ergebnis aus dem G-Code (wie „Fräsergebnis“), sonst mit Wänden bis zur Tiefe.
//! Kamera und 2D-Ansicht bleiben gleich: wer den Zoom der Zeichenfläche ändert (Alles zeigen …), ändert auch die Kamera.
//! Beim Ausschalten kommt die alte 2D-Ansicht wieder.
//!
//! Hier: Ein/Aus, Leiste, Kamera (Rechnung, vorher design3dMath.ts), Maus (drehen, verschieben, Zoom), Tiefen-Griff, Bett, Rohteil,
//! Wände, Backen und Werkzeug-Reihe (für die Rust-Ausgabe d3.rs als Angaben, für die bisherige Ausgabe als Netze), wann
//! neu gerechnet wird und das Bild. Beim Aufrufer (host) bleiben die Editor-Maus, das Malen der Zeichnung, G-Code und
//! Fräsergebnis (carve, carveScene), der 3D-Körper und die Zeichen-Ausgabe (Design3dRust / Design3dGl).
//! Nur Anzeige und Bearbeitung der Formen – an die Maschine geht von hier nichts.
use crate::fixw::{get, js_str, mcall, num, obj, storage, Host};
use js_sys::{Array, Float32Array, Float64Array, Function, JsString, Object, Promise, Reflect, JSON};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{AddEventListenerOptions, HtmlCanvasElement, HtmlElement, HtmlInputElement, MouseEvent, PointerEvent, WheelEvent};

const KEY: &str = "cnc_craft_design3d";
/// Statuszeile der Zeichenfläche bleibt unten sichtbar
const BAR: f64 = 22.0;
/// gröber als das Fenster „3D-Ansicht“: hier wird nach jeder Änderung neu gerechnet
const CARVE_CELLS: f64 = 600_000.0;
/// mehr Wände zeichnet der Entwurf (bisherige Ausgabe) nicht
const MAX_POINTS: f64 = 150_000.0;
/// MM_TO_PIXEL aus shapeTransform.ts
const MM: f64 = 2.0;

// ------------------------------------------------------------------ Rechnung (vorher design3dMath.ts)

const FOV: f64 = 0.6;
const MIN_EL: f64 = 0.14;
const MAX_EL: f64 = std::f64::consts::FRAC_PI_2;
const PI: f64 = std::f64::consts::PI;

/// gleiche Rechnung wie Math.* im Browser. Für `cargo test` (ohne Browser) die Rechnung von Rust selbst – die Tests
/// (unten, vorher tests/design3d.test.ts) prüfen mit Toleranzen
mod m {
    #[cfg(target_arch = "wasm32")]
    pub use js_sys::Math::{cos, hypot, round, sin, tan};
    /// `+x.toFixed(d)`
    #[cfg(target_arch = "wasm32")]
    pub fn fixed(x: f64, d: u8) -> f64 {
        js_sys::Number::parse_float(&crate::fixw::fixed(x, d))
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub use native::*;
    #[cfg(not(target_arch = "wasm32"))]
    mod native {
        pub fn cos(x: f64) -> f64 {
            x.cos()
        }
        pub fn sin(x: f64) -> f64 {
            x.sin()
        }
        pub fn tan(x: f64) -> f64 {
            x.tan()
        }
        pub fn hypot(a: f64, b: f64) -> f64 {
            a.hypot(b)
        }
        /// Math.round
        pub fn round(x: f64) -> f64 {
            (x + 0.5).floor()
        }
        pub fn fixed(x: f64, d: u8) -> f64 {
            format!("{:.*}", d as usize, x).parse().unwrap_or(f64::NAN)
        }
    }
}
use m::{cos, hypot, round, sin, tan};

/// Math.max (NaN bleibt NaN, +0 vor −0)
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_positive() {
            a
        } else {
            b
        }
    } else {
        a.max(b)
    }
}
/// Math.min (NaN bleibt NaN, −0 vor +0)
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_negative() {
            a
        } else {
            b
        }
    } else {
        a.min(b)
    }
}
fn t2() -> f64 {
    tan(FOV / 2.0)
}

/// Kamera schaut auf einen Punkt der Material-Oberseite (Z = 0): Abstand, Drehung (yaw) und Höhe über der Ebene (el).
/// Welt in mm wie im G-Code: x rechts, y nach hinten, z nach oben. Bildschirm in Pixeln ab links oben.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cam {
    tx: f64,
    ty: f64,
    dist: f64,
    yaw: f64,
    el: f64,
}
#[derive(Clone, Copy, Debug)]
struct View {
    w: f64,
    h: f64,
}

fn clamp_cam(c: Cam) -> Cam {
    Cam {
        tx: c.tx,
        ty: c.ty,
        yaw: c.yaw,
        dist: jmin(50000.0, jmax(2.0, c.dist)),
        el: jmin(MAX_EL, jmax(MIN_EL, c.el)),
    }
}

type M4 = [f32; 16];
fn ident() -> M4 {
    let mut m = [0f32; 16];
    m[0] = 1.0;
    m[5] = 1.0;
    m[10] = 1.0;
    m[15] = 1.0;
    m
}
/// wie mul() mit Float32Array: rechnet mit Zahlen, legt jedes Ergebnis als f32 ab
fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0f64;
            for k in 0..4 {
                s += a[k * 4 + r] as f64 * b[c * 4 + k] as f64;
            }
            o[c * 4 + r] = s as f32;
        }
    }
    o
}
fn trans(x: f64, y: f64, z: f64) -> M4 {
    let mut m = ident();
    m[12] = x as f32;
    m[13] = y as f32;
    m[14] = z as f32;
    m
}
fn rot_x(a: f64) -> M4 {
    let (c, s) = (cos(a), sin(a));
    let mut m = ident();
    m[5] = c as f32;
    m[6] = s as f32;
    m[9] = -s as f32;
    m[10] = c as f32;
    m
}
fn rot_z(a: f64) -> M4 {
    let (c, s) = (cos(a), sin(a));
    let mut m = ident();
    m[0] = c as f32;
    m[1] = s as f32;
    m[4] = -s as f32;
    m[5] = c as f32;
    m
}
/// Welt → Bildschirm-Matrix (size = Größe der Szene, damit nichts abgeschnitten wird) – für die bisherige Ausgabe
fn matrix(c: Cam, v: View, size: f64) -> M4 {
    let view = mul(
        &trans(0.0, 0.0, -c.dist),
        &mul(&rot_x(-(PI / 2.0 - c.el)), &mul(&rot_z(c.yaw), &trans(-c.tx, -c.ty, 0.0))),
    );
    let near = jmax(0.5, c.dist * 0.02);
    let far = c.dist + size * 4.0 + 1000.0;
    let f = 1.0 / t2();
    let mut p = [0f32; 16];
    p[0] = (f / (v.w / v.h)) as f32;
    p[5] = f as f32;
    p[10] = ((far + near) / (near - far)) as f32;
    p[11] = -1.0;
    p[14] = ((2.0 * far * near) / (near - far)) as f32;
    mul(&p, &view)
}

/// Punkt der Welt auf den Bildschirm. None = hinter der Kamera
fn project(c: Cam, v: View, x: f64, y: f64, z: f64) -> Option<(f64, f64)> {
    let (cy, sy, dx, dy) = (cos(c.yaw), sin(c.yaw), x - c.tx, y - c.ty);
    let (rx, ry) = (dx * cy - dy * sy, dx * sy + dy * cy);
    let a = PI / 2.0 - c.el;
    let (ca, sa) = (cos(a), sin(a));
    let (ux, uy, uz) = (rx, ry * ca + z * sa, -ry * sa + z * ca - c.dist);
    if uz > -1e-6 {
        return None;
    }
    let k = v.h / 2.0 / t2() / -uz;
    Some((v.w / 2.0 + ux * k, v.h / 2.0 - uy * k))
}

/// Wo trifft der Sehstrahl durch diesen Bildschirm-Punkt die Ebene Z = z? None = gar nicht (über dem Horizont)
fn on_plane(c: Cam, v: View, px: f64, py: f64, z: f64) -> Option<(f64, f64)> {
    let k = t2() / (v.h / 2.0);
    let (dx, dy, dz) = ((px - v.w / 2.0) * k, -(py - v.h / 2.0) * k, -1.0);
    let a = PI / 2.0 - c.el;
    let (ca, sa) = (cos(a), sin(a));
    // zurück in die Welt: erst Neigung, dann Drehung
    let back = |x: f64, y: f64, zz: f64| {
        let (ry, rz) = (y * ca - zz * sa, y * sa + zz * ca);
        let (cy, sy) = (cos(c.yaw), sin(c.yaw));
        (x * cy + ry * sy, -x * sy + ry * cy, rz)
    };
    let d = back(dx, dy, dz);
    let e = back(0.0, 0.0, c.dist);
    if d.2 > -1e-4 {
        return None;
    }
    let s = (z - e.2) / d.2;
    (s > 0.0).then(|| (c.tx + e.0 + d.0 * s, c.ty + e.1 + d.1 * s))
}

/// Bildschirm-Pixel je mm in der Mitte des Bildes
fn px_per_mm(c: Cam, v: View) -> f64 {
    v.h / 2.0 / t2() / c.dist
}
fn dist_for(pxmm: f64, v: View) -> f64 {
    v.h / 2.0 / t2() / pxmm
}

/// Zum Punkt p (auf der Ebene) hin zoomen: p bleibt unter der Maus
fn zoom_at(c: Cam, p: Option<(f64, f64)>, factor: f64) -> Cam {
    let n = clamp_cam(Cam {
        dist: c.dist * factor,
        ..c
    });
    let k = n.dist / c.dist;
    match p {
        None => n,
        Some((px, py)) => Cam {
            tx: px + (c.tx - px) * k,
            ty: py + (c.ty - py) * k,
            ..n
        },
    }
}

/// Tiefe ziehen: neue Tiefe (negativ) aus der Mausbewegung nach unten. Je flacher der Blick, desto direkter
fn drag_depth(c: Cam, v: View, z0: f64, dy_px: f64, max: f64, step: f64) -> f64 {
    let z = z0 - dy_px / (px_per_mm(c, v) * jmax(0.25, cos(c.el)));
    let r = round(jmax(-max, jmin(0.0, z)) / step) * step;
    if r.abs() < 1e-9 {
        0.0
    } else {
        m::fixed(r, 3)
    }
}

/// Rand des Rohteils um das gerechnete Stück herum: bis zu vier Rechtecke (x0, y0, x1, y1)
fn frame_rects(o: [f64; 4], i: [f64; 4]) -> Vec<[f64; 4]> {
    let i = [jmax(o[0], i[0]), jmax(o[1], i[1]), jmin(o[2], i[2]), jmin(o[3], i[3])];
    if !(i[2] > i[0] && i[3] > i[1]) {
        return vec![o];
    }
    [
        [o[0], o[1], o[2], i[1]],
        [o[0], i[3], o[2], o[3]],
        [o[0], i[1], i[0], i[3]],
        [i[2], i[1], o[2], i[3]],
    ]
    .into_iter()
    .filter(|r| r[2] - r[0] > 1e-6 && r[3] - r[1] > 1e-6)
    .collect()
}

/// Höhenraster auf das Rohteil zuschneiden (carveSim rechnet immer etwas Rand mit): Spalten i0..i1, Zeilen j0..j1.
/// None = liegt ganz daneben
fn crop_range(g: [f64; 5], b: [f64; 4]) -> Option<[f64; 4]> {
    let [gnx, gny, gx0, gy0, cell] = g;
    let i0 = jmax(0.0, round((b[0] - gx0) / cell));
    let i1 = jmin(gnx, round((b[2] - gx0) / cell));
    let j0 = jmax(0.0, round((b[1] - gy0) / cell));
    let j1 = jmin(gny, round((b[3] - gy0) / cell));
    (!(i1 - i0 < 2.0 || j1 - j0 < 2.0)).then_some([i0, i1, j0, j1])
}
fn crop_grid(g: &JsValue, b: [f64; 4]) -> Option<JsValue> {
    let (gnx, gny, gx0, gy0, cell) = (num(g, "nx"), num(g, "ny"), num(g, "x0"), num(g, "y0"), num(g, "cell"));
    let [i0, i1, j0, j1] = crop_range([gnx, gny, gx0, gy0, cell], b)?;
    let (nx, ny) = (i1 - i0, j1 - j0);
    if nx == gnx && ny == gny {
        return Some(g.clone());
    }
    let src: Float32Array = get(g, "h").unchecked_into();
    let h = Float32Array::new_with_length((nx * ny) as u32);
    let mut j = 0.0;
    while j < ny {
        let row = (j + j0) * gnx;
        h.set(&src.subarray((row + i0) as u32, (row + i1) as u32).into(), (j * nx) as u32);
        j += 1.0;
    }
    let out = Object::assign(&Object::new(), g.unchecked_ref());
    for (k, v) in [("nx", nx), ("ny", ny), ("x0", gx0 + i0 * cell), ("y0", gy0 + j0 * cell)] {
        let _ = Reflect::set(&out, &k.into(), &v.into());
    }
    let _ = Reflect::set(&out, &"h".into(), &h);
    Some(out.into())
}

// ------------------------------------------------------------------ Helfer

fn none(v: &JsValue) -> bool {
    v.is_null() || v.is_undefined()
}
fn doc() -> web_sys::Document {
    web_sys::window().and_then(|w| w.document()).expect("document")
}
fn win() -> web_sys::Window {
    web_sys::window().expect("window")
}
fn now() -> f64 {
    win().performance().map(|p| p.now()).unwrap_or(0.0)
}
fn listen<Ev: wasm_bindgen::convert::FromWasmAbi + 'static>(el: &impl AsRef<web_sys::EventTarget>, ev: &str, f: impl Fn(Ev) + 'static) {
    let cb = Closure::<dyn Fn(Ev)>::new(f).into_js_value();
    let _ = el.as_ref().add_event_listener_with_callback(ev, cb.unchecked_ref());
}
/// clientX/clientY als Zahl (können Bruchteile haben)
fn cx(e: &impl AsRef<JsValue>) -> f64 {
    num(e.as_ref(), "clientX")
}
fn cy(e: &impl AsRef<JsValue>) -> f64 {
    num(e.as_ref(), "clientY")
}
fn ja(items: &[JsValue]) -> JsValue {
    items.iter().collect::<Array>().into()
}
/// `{ ...m, ...extra }`
#[allow(deprecated)]
fn with(m: &JsValue, extra: JsValue) -> JsValue {
    Object::assign2(&Object::new(), m.unchecked_ref(), extra.unchecked_ref()).into()
}
fn nums(v: &[f64]) -> JsValue {
    Array::from(&Float64Array::from(v)).into()
}
/// `JSON.stringify(v)` als Text ("undefined", wenn es keinen gibt – wie beim Zusammenhängen in TS)
fn jss(v: &JsValue) -> String {
    JSON::stringify(v)
        .ok()
        .map(JsValue::from)
        .and_then(|s| s.as_string())
        .unwrap_or_else(|| "undefined".into())
}
fn idx(a: &JsValue, i: f64) -> JsValue {
    if none(a) {
        return JsValue::UNDEFINED;
    }
    Reflect::get(a, &JsValue::from_f64(i)).unwrap_or(JsValue::UNDEFINED)
}
fn list(v: &JsValue) -> Vec<JsValue> {
    if Array::is_array(v) {
        v.clone().unchecked_into::<Array>().iter().collect()
    } else {
        vec![]
    }
}
/// `Number(v)`
#[allow(deprecated)]
fn number(v: &JsValue) -> f64 {
    js_sys::Number::new(v).value_of()
}
/// `Number(v) || 0`
fn num0(v: &JsValue) -> f64 {
    let n = number(v);
    if n == 0.0 || n.is_nan() {
        0.0
    } else {
        n
    }
}
/// `s.points?.length, s.points?.[0], s.points?.[s.points.length >> 1]`
fn pts_info(s: &JsValue) -> [JsValue; 3] {
    let p = get(s, "points");
    if none(&p) {
        return [JsValue::UNDEFINED, JsValue::UNDEFINED, JsValue::UNDEFINED];
    }
    let len = get(&p, "length");
    let half = ((number(&len) as i64 as i32) >> 1) as f64;
    [len, idx(&p, 0.0), idx(&p, half)]
}
/// rgb() aus design3d.ts: "#rrggbb" → [r, g, b] (0…1)
fn rgb(hex: &str) -> JsValue {
    let s = JsString::from(hex);
    let v: Vec<f64> = [1u32, 3, 5]
        .iter()
        .map(|&i| js_sys::Number::parse_int(&String::from(s.slice(i, i + 2)), 16) / 255.0)
        .collect();
    nums(&v)
}
fn style(el: &HtmlElement, k: &str, v: &str) {
    let _ = el.style().set_property(k, v);
}

// ------------------------------------------------------------------ Netze (bisherige Ausgabe)

struct Mesh {
    pos: Vec<f64>,
    nrm: Vec<f64>,
}
impl Mesh {
    fn new() -> Self {
        Mesh { pos: vec![], nrm: vec![] }
    }
}
fn mk_box(r: [f64; 4], z0: f64, z1: f64, color: JsValue, alpha: f64) -> JsValue {
    let mut m = Mesh::new();
    let [x0, y0, x1, y1] = r;
    let mut quad = |p: [[f64; 3]; 4], n: [f64; 3]| {
        for i in [0, 1, 2, 0, 2, 3] {
            m.pos.extend_from_slice(&p[i]);
            m.nrm.extend_from_slice(&n);
        }
    };
    quad([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], [0.0, 0.0, 1.0]);
    quad([[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0]], [0.0, 0.0, -1.0]);
    quad([[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], [0.0, -1.0, 0.0]);
    quad([[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], [0.0, 1.0, 0.0]);
    quad([[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]], [-1.0, 0.0, 0.0]);
    quad([[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], [1.0, 0.0, 0.0]);
    obj(&[
        ("pos", nums(&m.pos)),
        ("nrm", nums(&m.nrm)),
        ("color", color),
        ("alpha", alpha.into()),
    ])
}
fn cylinder(x: f64, y: f64, r: f64, z0: f64, z1: f64, color: JsValue) -> JsValue {
    let mut m = Mesh::new();
    let n = 24.0;
    for i in 0..24 {
        let i = i as f64;
        let a = (i / n) * 2.0 * PI;
        let b = ((i + 1.0) / n) * 2.0 * PI;
        let (c0, s0, c1, s1) = (cos(a), sin(a), cos(b), sin(b));
        let p = |c: f64, q: f64, z: f64| [x + c * r, y + q * r, z];
        for v in [
            p(c0, s0, z0),
            p(c1, s1, z0),
            p(c1, s1, z1),
            p(c0, s0, z0),
            p(c1, s1, z1),
            p(c0, s0, z1),
            [x, y, z1],
            p(c0, s0, z1),
            p(c1, s1, z1),
        ] {
            m.pos.extend_from_slice(&v);
        }
        m.nrm.extend_from_slice(&[
            c0, s0, 0.0, c1, s1, 0.0, c1, s1, 0.0, c0, s0, 0.0, c1, s1, 0.0, c0, s0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0,
        ]);
    }
    obj(&[("pos", nums(&m.pos)), ("nrm", nums(&m.nrm)), ("color", color)])
}

// ------------------------------------------------------------------ Zustand

struct S {
    el: Option<HtmlCanvasElement>,
    ui: Option<HtmlElement>,
    gl: JsValue,
    rust: bool,
    cam: Cam,
    saved2d: [f64; 3],
    wrote: [f64; 3],
    /// Kamera, für die das Zeichnungs-Bild gemalt wurde
    sheet_at: String,
    show_result: bool,
    last_far: Option<(f64, f64)>,
    carve3d: JsValue,
    carve_key: String,
    carve_gcode: String,
    carve_timer: i32,
    carve_run: f64,
    carve_wait: f64,
    block_key: String,
    walls_key: String,
    bed_key: String,
    body_key: String,
    sheet_cv: Option<HtmlCanvasElement>,
    sheet_timer: i32,
    plane: Option<Closure<dyn Fn(MouseEvent) -> JsValue>>,
}
struct D {
    h: Host,
    base: HtmlCanvasElement,
    s: RefCell<S>,
    run_carve: RefCell<Option<Function>>,
    sheet_done: RefCell<Option<Function>>,
}
type Dr = Rc<D>;

impl D {
    fn app(&self) -> JsValue {
        self.h.call("app", &[])
    }
    fn yes(&self, k: &str) -> bool {
        self.h.call(k, &[]).is_truthy()
    }
    fn bed(&self) -> (f64, f64) {
        let b = self.h.call("bed", &[]);
        (num(&b, "w"), num(&b, "h"))
    }
    fn redraw(&self) {
        self.h.call("redraw", &[]);
    }
    fn light(&self) -> bool {
        self.yes("light")
    }
    fn is_ko(&self, s: &JsValue) -> bool {
        self.h.call("isKeepOut", &[s.clone()]).is_truthy()
    }
    fn view(&self) -> View {
        let s = self.s.borrow();
        let el = s.el.as_ref().expect("el");
        View {
            w: jmax(1.0, el.client_width() as f64),
            h: jmax(1.0, el.client_height() as f64),
        }
    }
    fn can_show(&self) -> bool {
        !self.yes("isLathe") && !(self.yes("rotaryOn") && !self.yes("isPlasma"))
    }
    fn cam(&self) -> Cam {
        self.s.borrow().cam
    }
    fn info(&self, t: &str) {
        let ui = self.s.borrow().ui.clone();
        if let Some(i) = ui.and_then(|u| u.query_selector("#d3-info").ok().flatten()) {
            i.set_text_content(Some(t));
        }
    }
}

/// Kamera als Objekt (Reihenfolge wie clampCam: tx, ty, yaw, dist, el)
fn cam_js(c: Cam) -> JsValue {
    obj(&[
        ("tx", c.tx.into()),
        ("ty", c.ty.into()),
        ("yaw", c.yaw.into()),
        ("dist", c.dist.into()),
        ("el", c.el.into()),
    ])
}

// ------------------------------------------------------------------ Ein / Aus

#[wasm_bindgen]
pub fn d3w_open(base: HtmlCanvasElement, host: JsValue) -> JsValue {
    let h = Host(host);
    // gemerkt: Fräsergebnis zeigen (Standard an)
    let show = match storage().and_then(|st| st.get_item(KEY).ok().flatten()) {
        None => true,
        Some(t) => {
            let t = if t.is_empty() { "{}".to_string() } else { t };
            match JSON::parse(&t) {
                Ok(v) if v.is_object() => get(&v, "result") != JsValue::FALSE,
                _ => true,
            }
        }
    };
    let d: Dr = Rc::new(D {
        h,
        base,
        s: RefCell::new(S {
            el: None,
            ui: None,
            gl: JsValue::UNDEFINED,
            rust: false,
            cam: Cam {
                tx: 150.0,
                ty: 150.0,
                dist: 500.0,
                yaw: -0.45,
                el: 0.75,
            },
            saved2d: [1.0, 0.0, 0.0],
            wrote: [0.0, 0.0, 0.0],
            sheet_at: String::new(),
            show_result: show,
            last_far: None,
            carve3d: JsValue::NULL,
            carve_key: String::new(),
            carve_gcode: String::new(),
            carve_timer: 0,
            carve_run: 0.0,
            carve_wait: 500.0,
            block_key: String::new(),
            walls_key: String::new(),
            bed_key: String::new(),
            body_key: String::new(),
            sheet_cv: None,
            sheet_timer: 0,
            plane: None,
        }),
        run_carve: RefCell::new(None),
        sheet_done: RefCell::new(None),
    });
    {
        let d2 = d.clone();
        *d.run_carve.borrow_mut() = Some(Closure::<dyn Fn()>::new(move || run_carve(&d2)).into_js_value().unchecked_into());
        let d2 = d.clone();
        let f = Closure::<dyn Fn()>::new(move || {
            if d2.s.borrow().el.is_none() {
                return;
            }
            let at = format!("{:?}|{:?}", key_cam(d2.cam()), key_view(d2.view()));
            d2.s.borrow_mut().sheet_at = at;
            d2.redraw();
        });
        *d.sheet_done.borrow_mut() = Some(f.into_js_value().unchecked_into());
    }
    if let Some(b) = doc().get_element_by_id("btn-design3d") {
        let d2 = d.clone();
        listen(&b, "click", move |_: web_sys::Event| toggle(&d2));
    }
    let mode_ev = get(&d.h.0, "modeEvent").as_string().unwrap_or_default();
    {
        let d2 = d.clone();
        listen(&win(), &mode_ev, move |_: web_sys::Event| {
            if d2.s.borrow().el.is_some() && !d2.can_show() {
                close(&d2);
            }
        });
    }
    for e in ["cnc-stock-changed", "cnc-places-changed", "cnc-magazine-changed"] {
        let d2 = d.clone();
        listen(&win(), e, move |_: web_sys::Event| {
            if d2.s.borrow().el.is_none() {
                return;
            }
            if !d2.can_show() {
                close(&d2);
                return;
            }
            d2.s.borrow_mut().carve_key.clear();
            d2.redraw();
        });
    }
    let api = Object::new();
    let d2 = d.clone();
    let on = Closure::<dyn Fn() -> bool>::new(move || d2.s.borrow().el.is_some());
    let d2 = d.clone();
    let tog = Closure::<dyn Fn()>::new(move || toggle(&d2));
    let d2 = d.clone();
    let paint_f = Closure::<dyn Fn(JsValue, JsValue)>::new(move |ctx, canvas| paint(&d2, &ctx, &canvas));
    let _ = Reflect::set(&api, &"on".into(), &on.into_js_value());
    let _ = Reflect::set(&api, &"toggle".into(), &tog.into_js_value());
    let _ = Reflect::set(&api, &"paint".into(), &paint_f.into_js_value());
    api.into()
}

/// gleiche Werte → gleicher Text (wie JSON.stringify([cam, v]) – nur zum Vergleichen)
fn key_cam(c: Cam) -> [String; 5] {
    [js_str(c.tx), js_str(c.ty), js_str(c.yaw), js_str(c.dist), js_str(c.el)]
}
fn key_view(v: View) -> [String; 2] {
    [js_str(v.w), js_str(v.h)]
}

fn toggle(d: &Dr) {
    if d.s.borrow().el.is_some() {
        close(d);
        return;
    }
    if !d.can_show() {
        d.h.log(&d.h.t("d3.notHere"));
        return;
    }
    open(d);
}

const UI_HTML: &str = r#"
    <div class="design3d-bar">
      <button type="button" class="btn-secondary btn-compact" data-v="top"></button>
      <button type="button" class="btn-secondary btn-compact" data-v="3d"></button>
      <button type="button" class="btn-secondary btn-compact" data-v="front"></button>
      <label class="eng-ck only-mill"><input type="checkbox" id="d3-result"> <span></span></label>
      <span class="design3d-info" id="d3-info"></span>
    </div>
    <div class="design3d-hint"></div>
    <button type="button" class="design3d-depth" id="d3-depth" style="display:none;"></button>"#;

fn open(d: &Dr) {
    let Some(holder) = d.base.parent_element().and_then(|p| p.dyn_into::<HtmlElement>().ok()) else {
        return;
    };
    style(&holder, "position", "relative");
    let c: HtmlCanvasElement = doc().create_element("canvas").expect("canvas").unchecked_into();
    c.set_id("design3d");
    c.set_class_name("design3d");
    let _ = holder.append_child(&c);
    // Schalter „Rust“: Rust zeichnet; geht das nicht, wie bisher (entscheidet der Aufrufer)
    let g = d.h.call("newGl", &[c.clone().into()]);
    if none(&g) {
        c.remove();
        d.h.log(&d.h.t("v3d.noGl"));
        return;
    }
    let st = d.app();
    {
        let mut s = d.s.borrow_mut();
        s.gl = get(&g, "gl");
        s.rust = get(&g, "rust").is_truthy();
        s.el = Some(c.clone());
        s.saved2d = [num(&st, "scale"), num(&st, "offsetX"), num(&st, "offsetY")];
    }
    let ui: HtmlElement = doc().create_element("div").expect("div").unchecked_into();
    ui.set_class_name("design3d-ui");
    ui.set_inner_html(UI_HTML);
    let _ = holder.append_child(&ui);
    let q = |sel: &str| ui.query_selector(sel).ok().flatten().map(|e| e.unchecked_into::<HtmlElement>());
    let set = |sel: &str, t: &str| {
        if let Some(e) = q(sel) {
            e.set_text_content(Some(t));
        }
    };
    set("[data-v=\"top\"]", &d.h.t("sim.viewTop"));
    set("[data-v=\"3d\"]", "3D");
    set("[data-v=\"front\"]", &d.h.t("sim.viewFront"));
    set(".eng-ck span", &d.h.t("v3d.modeCarve"));
    set(".design3d-hint", &d.h.t("d3.hint"));
    if let Ok(bs) = ui.query_selector_all("[data-v]") {
        for i in 0..bs.length() {
            let Some(b) = bs.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
                continue;
            };
            let d2 = d.clone();
            let b2 = b.clone();
            listen(&b, "click", move |_: web_sys::Event| {
                let v = b2.get_attribute("data-v").unwrap_or_default();
                let c = d2.cam();
                let yaw = if v == "3d" { -0.45 } else { 0.0 };
                let el = if v == "top" {
                    MAX_EL
                } else if v == "front" {
                    0.2
                } else {
                    0.75
                };
                set_cam(&d2, Cam { yaw, el, ..c });
            });
        }
    }
    if let Some(ck) = q("#d3-result").map(|e| e.unchecked_into::<HtmlInputElement>()) {
        ck.set_checked(d.s.borrow().show_result);
        let d2 = d.clone();
        let ck2 = ck.clone();
        listen(&ck, "change", move |_: web_sys::Event| {
            let on = ck2.checked();
            d2.s.borrow_mut().show_result = on;
            if let Some(stg) = storage() {
                let _ = stg.set_item(KEY, &jss(&obj(&[("result", on.into())])));
            }
            {
                let mut s = d2.s.borrow_mut();
                s.carve_key.clear();
                s.walls_key.clear();
            }
            d2.redraw();
        });
    }
    if let Some(b) = doc().get_element_by_id("btn-design3d") {
        let _ = b.class_list().add_1("active");
    }
    {
        let mut s = d.s.borrow_mut();
        s.ui = Some(ui.clone());
        s.wrote = [0.0, 0.0, 0.0];
        s.cam = Cam {
            yaw: -0.45,
            el: 0.75,
            ..s.cam
        };
    }
    from2d(d);
    {
        let mut s = d.s.borrow_mut();
        s.carve3d = JsValue::NULL;
        s.carve_key.clear();
        s.carve_gcode.clear();
        s.block_key.clear();
        s.walls_key.clear();
        s.bed_key.clear();
        s.body_key.clear();
        s.sheet_at.clear();
    }
    bind_mouse(d, &c);
    if let Some(hd) = q("#d3-depth") {
        depth_handle(d, &hd);
    }
    let d2 = d.clone();
    let plane = Closure::<dyn Fn(MouseEvent) -> JsValue>::new(move |e: MouseEvent| {
        let (x, y) = to_editor(&d2, &e);
        obj(&[("x", x.into()), ("y", y.into())])
    });
    d.h.call("setPlaneMouse", &[plane.as_ref().clone(), c.clone().into()]);
    d.s.borrow_mut().plane = Some(plane);
    d.redraw();
}

fn close(d: &Dr) {
    let (el, ui, gl, ct, stt) = {
        let s = d.s.borrow();
        let Some(el) = s.el.clone() else { return };
        (el, s.ui.clone(), s.gl.clone(), s.carve_timer, s.sheet_timer)
    };
    d.h.call("setPlaneMouse", &[JsValue::NULL, JsValue::NULL]);
    win().clear_timeout_with_handle(ct);
    win().clear_timeout_with_handle(stt);
    d.s.borrow_mut().carve_run += 1.0;
    mcall(&gl, "destroy", &[]);
    el.remove();
    if let Some(u) = &ui {
        u.remove();
    }
    let saved = {
        let mut s = d.s.borrow_mut();
        s.gl = JsValue::UNDEFINED;
        s.el = None;
        s.ui = None;
        s.plane = None;
        s.saved2d
    };
    if let Some(b) = doc().get_element_by_id("btn-design3d") {
        let _ = b.class_list().remove_1("active");
    }
    let st = d.app();
    for (k, v) in ["scale", "offsetX", "offsetY"].iter().zip(saved) {
        let _ = Reflect::set(&st, &(*k).into(), &v.into());
    }
    d.redraw();
}

// ------------------------------------------------------------------ Kamera ↔ Ansicht der Zeichenfläche

fn base_view(d: &D) -> View {
    View {
        w: d.base.width() as f64,
        h: jmax(1.0, d.base.height() as f64 - BAR),
    }
}

/// 2D-Ansicht → Kamera (beim Einschalten und wenn z. B. „Alles zeigen“ den Zoom geändert hat)
fn from2d(d: &Dr) {
    let st = d.app();
    let bed_h = d.bed().1 * MM;
    let v = base_view(d);
    let (scale, ox, oy) = (num(&st, "scale"), num(&st, "offsetX"), num(&st, "offsetY"));
    let x = (v.w / 2.0 - ox) / scale / MM;
    let y = (bed_h - (v.h / 2.0 - oy) / scale) / MM;
    let c = d.cam();
    d.s.borrow_mut().cam = clamp_cam(Cam {
        tx: x,
        ty: y,
        dist: dist_for(scale * MM, v),
        ..c
    });
    to2d(d);
}
/// Kamera → 2D-Ansicht: gleich viele Pixel je mm, gleiche Mitte. So passen Griffe, Fang und Klick-Abstände
fn to2d(d: &Dr) {
    let st = d.app();
    let bed_h = d.bed().1 * MM;
    let v = base_view(d);
    let c = d.cam();
    let scale = px_per_mm(c, v) / MM;
    let ox = v.w / 2.0 - c.tx * MM * scale;
    let oy = v.h / 2.0 - (bed_h - c.ty * MM) * scale;
    for (k, val) in [("scale", scale), ("offsetX", ox), ("offsetY", oy)] {
        let _ = Reflect::set(&st, &k.into(), &val.into());
    }
    d.s.borrow_mut().wrote = [scale, ox, oy];
}
fn set_cam(d: &Dr, c: Cam) {
    d.s.borrow_mut().cam = clamp_cam(c);
    to2d(d);
    d.redraw();
}

/// Maus im 3D-Bild → Pixel der Zeichenfläche (für die Maus-Logik des Editors)
fn to_editor(d: &Dr, e: &MouseEvent) -> (f64, f64) {
    let Some(el) = d.s.borrow().el.clone() else { return (0.0, 0.0) };
    let r = el.get_bounding_client_rect();
    let p = on_plane(d.cam(), d.view(), cx(&e) - r.left(), cy(&e) - r.top(), 0.0).or(d.s.borrow().last_far);
    let Some(p) = p else { return (0.0, 0.0) };
    d.s.borrow_mut().last_far = Some(p);
    // toScreen() aus editorState
    let st = d.app();
    let bed_h = d.bed().1 * MM;
    let (scale, ox, oy) = (num(&st, "scale"), num(&st, "offsetX"), num(&st, "offsetY"));
    (p.0 * MM * scale + ox, (bed_h - p.1 * MM) * scale + oy)
}

// ------------------------------------------------------------------ Maus: rechts/Hand = drehen, Mitte = verschieben, Rad = Zoom, links = Editor

struct Drag {
    /// 0 = nichts, 1 = drehen, 2 = verschieben
    mode: u8,
    lx: f64,
    ly: f64,
    moved: f64,
    menu: Option<MouseEvent>,
}

fn bind_mouse(d: &Dr, c: &HtmlCanvasElement) {
    let ms = Rc::new(RefCell::new(Drag {
        mode: 0,
        lx: 0.0,
        ly: 0.0,
        moved: 0.0,
        menu: None,
    }));
    let local = {
        let c = c.clone();
        move |e: &MouseEvent| {
            let r = c.get_bounding_client_rect();
            (cx(&e) - r.left(), cy(&e) - r.top())
        }
    };
    let move_f: Function = {
        let (d, ms, c) = (d.clone(), ms.clone(), c.clone());
        Closure::<dyn Fn(MouseEvent)>::new(move |e: MouseEvent| {
            let mode = ms.borrow().mode;
            if mode == 0 || d.s.borrow().el.is_none() {
                return;
            }
            let (lx, ly) = (ms.borrow().lx, ms.borrow().ly);
            let (ex, ey) = (cx(&e), cy(&e));
            let (dx, dy) = (ex - lx, ey - ly);
            let cam = d.cam();
            if mode == 2 {
                let r = c.get_bounding_client_rect();
                let v = d.view();
                let a = on_plane(cam, v, lx - r.left(), ly - r.top(), 0.0);
                let b = on_plane(cam, v, ex - r.left(), ey - r.top(), 0.0);
                if let (Some(a), Some(b)) = (a, b) {
                    set_cam(
                        &d,
                        Cam {
                            tx: cam.tx + a.0 - b.0,
                            ty: cam.ty + a.1 - b.1,
                            ..cam
                        },
                    );
                }
            } else {
                set_cam(
                    &d,
                    Cam {
                        yaw: cam.yaw + dx * 0.008,
                        el: cam.el + dy * 0.008,
                        ..cam
                    },
                );
            }
            let mut m = ms.borrow_mut();
            m.moved += dx.abs() + dy.abs();
            m.lx = ex;
            m.ly = ey;
        })
        .into_js_value()
        .unchecked_into()
    };
    let up_slot: Rc<RefCell<Option<Function>>> = Rc::new(RefCell::new(None));
    let up_f: Function = {
        let (d, ms, move_f, up_slot, local) = (d.clone(), ms.clone(), move_f.clone(), up_slot.clone(), local.clone());
        Closure::<dyn Fn(MouseEvent)>::new(move |_e: MouseEvent| {
            let _ = win().remove_event_listener_with_callback("mousemove", &move_f);
            if let Some(u) = up_slot.borrow().as_ref() {
                let _ = win().remove_event_listener_with_callback("mouseup", u);
            }
            let (was, m, moved) = {
                let mut s = ms.borrow_mut();
                let r = (s.mode, s.menu.take(), s.moved);
                s.mode = 0;
                r
            };
            // Rechtsklick ohne Ziehen: wie in 2D (Linie beenden, Abbrechen oder Menü)
            if let (1, Some(m)) = (was, m) {
                if moved < 5.0 && d.s.borrow().el.is_some() {
                    let p = to_editor(&d, &m);
                    d.h.call("onMouseDown", &[m.clone().into(), p.0.into(), p.1.into()]);
                    let live = get(&d.h.0, "live");
                    if get(&live, "menuOk").is_truthy() {
                        let _ = Reflect::set(&live, &"menuOk".into(), &JsValue::FALSE);
                        let (lx, ly) = local(&m);
                        if let Some(w) = on_plane(d.cam(), d.view(), lx, ly, 0.0) {
                            d.h.call(
                                "openCanvasMenu",
                                &[
                                    cx(&m).into(),
                                    cy(&m).into(),
                                    p.0.into(),
                                    p.1.into(),
                                    (w.0 * MM).into(),
                                    (w.1 * MM).into(),
                                ],
                            );
                        }
                    }
                }
            }
        })
        .into_js_value()
        .unchecked_into()
    };
    *up_slot.borrow_mut() = Some(up_f.clone());
    listen(c, "contextmenu", |e: web_sys::Event| e.prevent_default());
    // vor der Editor-Maus (mouseEngine hängt am selben Bild): Drehen und Verschieben fangen wir ab
    {
        let (d, ms) = (d.clone(), ms.clone());
        listen(c, "mousedown", move |e: MouseEvent| {
            let b = e.button();
            let live = get(&d.h.0, "live");
            let hand =
                b == 0 && (d.h.call("currentTool", &[]).as_string().as_deref() == Some("pan") || get(&live, "spaceDown").is_truthy());
            if b == 0 && !hand {
                return;
            }
            e.prevent_default();
            e.stop_immediate_propagation();
            if let Some(a) = doc().active_element() {
                mcall(&a, "blur", &[]);
            }
            let pan = b == 1 || (hand && (get(&live, "spaceDown").is_truthy() || e.shift_key())) || (b == 2 && e.shift_key());
            {
                let mut m = ms.borrow_mut();
                m.mode = if pan { 2 } else { 1 };
                m.menu = (b == 2 && !e.shift_key()).then(|| e.clone());
                m.lx = cx(&e);
                m.ly = cy(&e);
                m.moved = 0.0;
            }
            let _ = win().add_event_listener_with_callback("mousemove", &move_f);
            let _ = win().add_event_listener_with_callback("mouseup", &up_f);
        });
    }
    {
        let d = d.clone();
        let local = local.clone();
        let f = Closure::<dyn Fn(WheelEvent)>::new(move |e: WheelEvent| {
            e.prevent_default();
            let (px, py) = local(&*e);
            let cam = d.cam();
            let p = on_plane(cam, d.view(), px, py, 0.0);
            set_cam(&d, zoom_at(cam, p, if e.delta_y() < 0.0 { 1.0 / 1.15 } else { 1.15 }));
        })
        .into_js_value();
        let o = AddEventListenerOptions::new();
        o.set_passive(false);
        let _ = c.add_event_listener_with_callback_and_add_event_listener_options("wheel", f.unchecked_ref(), &o);
    }
    {
        let d = d.clone();
        listen(c, "dblclick", move |e: MouseEvent| {
            let p = to_editor(&d, &e);
            d.h.call("onDoubleClick", &[e.into(), p.0.into(), p.1.into()]);
            d.redraw();
        });
    }
    {
        let d = d.clone();
        let c2 = c.clone();
        listen(c, "mousemove", move |_: MouseEvent| {
            d.h.call("updateCursor", &[]);
            let cur = d.base.style().get_property_value("cursor").unwrap_or_default();
            style(&c2, "cursor", &cur);
        });
    }
}

/// Griff an der Unterkante der Auswahl: Tiefe mit der Maus ziehen (nur Fräse)
fn depth_handle(d: &Dr, hd: &HtmlElement) {
    let start: Rc<RefCell<Option<(f64, f64)>>> = Rc::new(RefCell::new(None));
    {
        let (d, start, hd2) = (d.clone(), start.clone(), hd.clone());
        listen(hd, "pointerdown", move |e: PointerEvent| {
            let s = depth_shapes(&d);
            if s.is_empty() {
                return;
            }
            e.prevent_default();
            e.stop_propagation();
            *start.borrow_mut() = Some((cy(&e), num0(&get(&s[0], "millingDepth"))));
            let _ = hd2.set_pointer_capture(e.pointer_id());
        });
    }
    {
        let (d, start) = (d.clone(), start.clone());
        listen(hd, "pointermove", move |e: PointerEvent| {
            let Some((y, z0)) = *start.borrow() else { return };
            let z = drag_depth(d.cam(), d.view(), z0, cy(&e) - y, 300.0, if e.shift_key() { 0.01 } else { 0.1 });
            for s in depth_shapes(&d) {
                let _ = Reflect::set(&s, &"millingDepth".into(), &z.into());
            }
            d.h.call("updateDims", &[]);
            d.redraw();
        });
    }
    for ev in ["pointerup", "pointercancel"] {
        let (d, start) = (d.clone(), start.clone());
        listen(hd, ev, move |_: PointerEvent| {
            if start.borrow_mut().take().is_none() {
                return;
            }
            d.h.call("checkpoint", &[]);
            d.redraw();
        });
    }
}
fn depth_shapes(d: &D) -> Vec<JsValue> {
    if !d.yes("isMill") {
        return vec![];
    }
    list(&d.h.call("selectedShapes", &[]))
        .into_iter()
        .filter(|s| !d.is_ko(s) && get(s, "type").as_string().as_deref() != Some("image"))
        .collect()
}

// ------------------------------------------------------------------ Szene

/// Dicke des Materials: eingetragen, sonst aus der Zeichnung
fn thickness(d: &D) -> f64 {
    let s = d.h.call("stock", &[]);
    let th = num(&s, "thick");
    if th > 0.0 {
        return th;
    }
    let shapes = list(&get(&d.app(), "shapes"));
    let from = |k: &str, lo: f64, hi: f64| {
        let mut m = lo;
        for x in &shapes {
            let v = get(&d.h.call(k, &[x.clone()]), "thickness");
            m = jmax(m, if v.is_truthy() { number(&v) } else { 0.0 });
        }
        jmax(m, hi)
    };
    if d.yes("isLaser") {
        return from("layer", 0.5, 3.0);
    }
    if d.yes("isPlasma") {
        return from("cut", 0.5, 2.0);
    }
    shapes
        .iter()
        .filter(|x| !d.is_ko(x))
        .fold(6.0, |m, x| jmax(m, num0(&get(x, "millingDepth")).abs()))
}

/// Fläche des Materials: eingetragenes Rohteil, sonst rund um die Zeichnung (x0, y0, x1, y1)
fn block_rect(d: &D) -> Option<[f64; 4]> {
    let s = d.h.call("ownStock", &[]);
    if s.is_truthy() {
        let (x, y) = (num(&s, "x"), num(&s, "y"));
        return Some([x, y, x + num(&s, "w"), y + num(&s, "h")]);
    }
    let parts: Array = list(&get(&d.app(), "shapes")).into_iter().filter(|x| !d.is_ko(x)).collect();
    let b = d.h.call("bounds", &[parts.into()]);
    b.is_truthy().then(|| {
        [
            num(&b, "minX") / MM - 12.0,
            num(&b, "minY") / MM - 12.0,
            num(&b, "maxX") / MM + 12.0,
            num(&b, "maxY") / MM + 12.0,
        ]
    })
}
fn box_js(r: Option<[f64; 4]>) -> JsValue {
    match r {
        None => JsValue::NULL,
        Some(r) => obj(&[("x0", r[0].into()), ("y0", r[1].into()), ("x1", r[2].into()), ("y1", r[3].into())]),
    }
}

fn build_bed(d: &D, t: f64) {
    let (bw, bh) = d.bed();
    let light = d.light();
    let key = format!("{}|{}|{}|{}", js_str(bw), js_str(bh), js_str(t), light);
    let (gl, rust) = {
        let mut s = d.s.borrow_mut();
        if key == s.bed_key {
            return;
        }
        s.bed_key = key;
        (s.gl.clone(), s.rust)
    };
    if rust {
        mcall(&gl, "bed", &[bw.into(), bh.into(), t.into(), light.into()]);
        return;
    }
    let big = jmax(bw, bh);
    let step = if big > 2500.0 {
        100.0
    } else if big > 800.0 {
        50.0
    } else {
        10.0
    };
    let z = -t - 0.05;
    let (mut grid, mut edge) = (Mesh::new(), Mesh::new());
    let line = |m: &mut Mesh, p: [f64; 6]| {
        m.pos.extend_from_slice(&p);
        m.nrm.extend_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    };
    let mut x = step;
    while x < bw {
        line(&mut grid, [x, 0.0, z, x, bh, z]);
        x += step;
    }
    let mut y = step;
    while y < bh {
        line(&mut grid, [0.0, y, z, bw, y, z]);
        y += step;
    }
    line(&mut edge, [0.0, 0.0, z, bw, 0.0, z]);
    line(&mut edge, [bw, 0.0, z, bw, bh, z]);
    line(&mut edge, [bw, bh, z, 0.0, bh, z]);
    line(&mut edge, [0.0, bh, z, 0.0, 0.0, z]);
    let gc = if light { [0.78, 0.78, 0.82] } else { [0.2, 0.2, 0.25] };
    let grid = obj(&[
        ("pos", nums(&grid.pos)),
        ("nrm", nums(&grid.nrm)),
        ("lines", true.into()),
        ("color", nums(&gc)),
    ]);
    let edge = obj(&[
        ("pos", nums(&edge.pos)),
        ("nrm", nums(&edge.nrm)),
        ("lines", true.into()),
        ("color", nums(&[1.0, 0.3, 0.3])),
    ]);
    let pc = if light { [0.93, 0.93, 0.95] } else { [0.1, 0.1, 0.12] };
    let plate = mk_box([0.0, 0.0, bw, bh], z - 1.0, z - 0.05, nums(&pc), 1.0);
    mcall(&gl, "set", &["bed".into(), ja(&[plate, grid, edge])]);
}

fn has_body(d: &D) -> bool {
    d.yes("isMill")
        && list(&d.h.call("features", &[]))
            .iter()
            .any(|e| !get(&get(e, "f"), "off").is_truthy())
}
/// Körper da, aber noch keine Fräsformen daraus: dann ist das Fräsergebnis der Skizze sinnlos – der Körper wird gezeigt
fn body_preferred(d: &D) -> bool {
    has_body(d) && !list(&get(&d.app(), "shapes")).iter().any(|s| get(s, "from3d").is_truthy())
}
fn body_shown(d: &D) -> bool {
    has_body(d) && (body_preferred(d) || !d.s.borrow().carve3d.is_truthy())
}
fn want_carve(d: &D) -> bool {
    d.s.borrow().show_result && d.yes("isMill") && !d.yes("jobActive") && !body_preferred(d)
}

fn build_block(d: &D, t: f64) {
    let r = block_rect(d);
    let mat = d.h.call("material", &[]);
    let (carve3d, run, gl, rust) = {
        let s = d.s.borrow();
        (s.carve3d.clone(), s.carve_run, s.gl.clone(), s.rust)
    };
    let key = jss(&ja(&[
        box_js(r),
        t.into(),
        get(&mat, "id"),
        (if carve3d.is_truthy() { run } else { 0.0 }).into(),
        d.yes("isLaser").into(),
        d.yes("isPlasma").into(),
        body_shown(d).into(),
    ]));
    {
        let mut s = d.s.borrow_mut();
        if key == s.block_key {
            return;
        }
        s.block_key = key;
    }
    let Some(r) = r else {
        if rust {
            mcall(&gl, "set", &["carve".into(), Array::new().into()]);
            mcall(
                &gl,
                "block",
                &[obj(&[
                    ("r", JsValue::NULL),
                    ("t", t.into()),
                    ("c", nums(&[0.0, 0.0, 0.0])),
                    ("a", 1.0.into()),
                ])],
            );
        } else {
            mcall(&gl, "set", &["block".into(), Array::new().into()]);
        }
        return;
    };
    let c = if d.yes("isPlasma") {
        nums(&[0.55, 0.57, 0.6])
    } else {
        let b = get(&mat, "base");
        nums(&[
            number(&idx(&b, 0.0)) / 255.0,
            number(&idx(&b, 1.0)) / 255.0,
            number(&idx(&b, 2.0)) / 255.0,
        ])
    };
    let crop = if carve3d.is_truthy() { crop_grid(&carve3d, r) } else { None };
    let carve_meshes = |crop: &JsValue| -> Vec<JsValue> {
        list(&d.h.call("carveScene", &[crop.clone(), mat.clone(), t.into()]))
            .into_iter()
            .map(|m| with(&m, obj(&[("offset", nums(&[0.0, 0.0, -t]))])))
            .collect()
    };
    let alpha = || {
        if body_shown(d) {
            0.22
        } else if carve3d.is_truthy() || !want_carve(d) {
            1.0
        } else {
            0.55
        }
    };
    if rust {
        // Rust: Rohteil (ganz oder als Rand) rechnet Rust, das Fräsergebnis kommt fertig
        let bx = nums(&r);
        // Material wie das Fräsergebnis (look.ts); Plasma zeigt weiter Blech-Grau
        let look = if d.yes("isPlasma") {
            JsValue::UNDEFINED
        } else {
            obj(&[("mat", mat.clone()), ("kind", 0.into()), ("top", 0.into()), ("deep", t.into())])
        };
        let Some(crop) = crop else {
            mcall(&gl, "set", &["carve".into(), Array::new().into()]);
            let a = alpha();
            mcall(
                &gl,
                "block",
                &[obj(&[("r", bx), ("t", t.into()), ("c", c), ("a", a.into()), ("look", look)])],
            );
            return;
        };
        let inner = crop_inner(&crop);
        mcall(&gl, "set", &["carve".into(), ja(&carve_meshes(&crop))]);
        mcall(
            &gl,
            "block",
            &[obj(&[
                ("r", bx),
                ("t", t.into()),
                ("c", c),
                ("a", 1.0.into()),
                ("inner", nums(&inner)),
                ("look", look),
            ])],
        );
        return;
    }
    // 3D-Körper sichtbar: Material nur noch als Hauch, damit man den Körper darin sieht
    let Some(crop) = crop else {
        let a = alpha();
        mcall(&gl, "set", &["block".into(), ja(&[mk_box(r, -t, -0.02, c, a)])]);
        return;
    };
    let inner = crop_inner(&crop);
    let mut all = carve_meshes(&crop);
    // Rest des Rohteils um das gerechnete Stück; Farbe wie die Oberseite dort (nur angedeutete Maserung)
    for f in frame_rects(r, inner) {
        all.push(mk_box(f, -t, 0.0, c.clone(), 1.0));
    }
    mcall(&gl, "set", &["block".into(), ja(&all)]);
}
fn crop_inner(crop: &JsValue) -> [f64; 4] {
    let (x0, y0, cell, nx, ny) = (
        num(crop, "x0"),
        num(crop, "y0"),
        num(crop, "cell"),
        num(crop, "nx"),
        num(crop, "ny"),
    );
    [x0 + cell / 2.0, y0 + cell / 2.0, x0 + (nx - 0.5) * cell, y0 + (ny - 0.5) * cell]
}

/// 3D-KÖRPER (Fenster „3D-Körper“) im Entwurf: Oberkante des Körpers auf Z 0 (Material-Oberseite) – genau so, wie
/// „Fräsformen erzeugen“ ihn fräsen würde. Nicht zusammen mit dem gerechneten Fräsergebnis (das zeigt dann schon das Ergebnis).
fn build_body(d: &D) {
    let gl = d.s.borrow().gl.clone();
    if !body_shown(d) {
        let had = !d.s.borrow().body_key.is_empty();
        if had {
            d.s.borrow_mut().body_key.clear();
            mcall(&gl, "set", &["body".into(), Array::new().into()]);
        }
        return;
    }
    let feats = list(&d.h.call("features", &[]));
    let ids = js_sys::Set::new(&JsValue::UNDEFINED);
    for e in &feats {
        for p in list(&get(&get(e, "f"), "profile")) {
            ids.add(&p);
        }
    }
    let fs: Array = feats.iter().map(|e| get(e, "f")).collect();
    let sh: Array = list(&get(&d.app(), "shapes"))
        .into_iter()
        .filter(|s| ids.has(&get(s, "id")))
        .map(|s| {
            let [n, p0, pm] = pts_info(&s);
            ja(&[
                get(&s, "id"),
                get(&s, "x"),
                get(&s, "y"),
                get(&s, "w"),
                get(&s, "h"),
                get(&s, "midX"),
                get(&s, "midY"),
                n,
                p0,
                pm,
            ])
        })
        .collect();
    let key = jss(&ja(&[fs.into(), sh.into()]));
    {
        let mut s = d.s.borrow_mut();
        if key == s.body_key {
            return;
        }
        s.body_key = key;
    }
    let shells = d.h.call("bodyNow", &[]);
    let b = d.h.call("shellBounds", &[shells.clone()]);
    if !b.is_truthy() {
        mcall(&gl, "set", &["body".into(), Array::new().into()]);
        return;
    }
    let z1 = num(&b, "z1");
    let out: Array = list(&d.h.call("shellMeshes", &[shells]))
        .into_iter()
        .map(|m| {
            let extra = obj(&[("color", nums(&[0.45, 0.66, 0.9])), ("offset", nums(&[0.0, 0.0, -z1]))]);
            with(&m, extra)
        })
        .collect();
    mcall(&gl, "set", &["body".into(), out.into()]);
}

/// Farbe der Wand einer Form
fn wall_color(d: &D, s: &JsValue, ko: bool, on: bool, light: bool) -> String {
    if ko {
        return "#ff4d4d".into();
    }
    if on {
        return if light { "#12924f" } else { "#34d17b" }.into();
    }
    if d.yes("isLaser") {
        let c = get(&d.h.call("layer", &[s.clone()]), "color");
        return if c.is_truthy() {
            c.as_string().unwrap_or_default()
        } else {
            "#ff4040".into()
        };
    }
    if d.yes("isPlasma") {
        return "#ff9f43".into();
    }
    d.h.call("modeColor", &[get(s, "millingMode")]).as_string().unwrap_or_default()
}

fn build_walls(d: &D, t: f64) {
    let st = d.app();
    let sel = js_sys::Set::new(&get(&st, "selectedShapeIds"));
    let fresh = d.s.borrow().carve3d.is_truthy();
    let shapes = list(&get(&st, "shapes"));
    let rows: Array = shapes
        .iter()
        .map(|s| {
            let [n, p0, pm] = pts_info(s);
            let ks = [
                "id",
                "x",
                "y",
                "w",
                "h",
                "midX",
                "midY",
                "radius",
                "millingDepth",
                "millingMode",
                "keepOut",
            ];
            let mut v: Vec<JsValue> = ks.iter().map(|k| get(s, k)).collect();
            v.extend([n, p0, pm]);
            ja(&v)
        })
        .collect();
    let stock = d.h.call("stock", &[]);
    let place = d.h.call("place", &[]);
    let rack = d.h.call("rack", &[]);
    let light = d.light();
    let key = jss(&ja(&[
        rows.into(),
        get(&st, "selectedShapeIds"),
        t.into(),
        fresh.into(),
        light.into(),
        place.clone(),
        get(&stock, "w"),
        get(&stock, "h"),
        get(&stock, "x"),
        get(&stock, "y"),
        rack.clone(),
    ]));
    let (gl, rust) = {
        let mut s = d.s.borrow_mut();
        if key == s.walls_key {
            return;
        }
        s.walls_key = key;
        (s.gl.clone(), s.rust)
    };
    let mill = d.yes("isMill");
    let mut infos: Vec<JsValue> = vec![];
    let mut out: Vec<JsValue> = vec![];
    // je Farbe ein Netz für Wände und eins für Kanten (bisherige Ausgabe)
    let mut by: Vec<(String, Mesh, Mesh, JsValue, bool)> = vec![];
    let mut order: Vec<(usize, bool)> = vec![];
    let mut points = 0.0;
    for s in &shapes {
        if get(s, "type").as_string().as_deref() == Some("image") {
            continue;
        }
        let ko = d.is_ko(s);
        let on = sel.has(&get(s, "id"));
        // Ergebnis ist zu sehen: Wände nur für die Auswahl und die Sperrzonen, sonst wird es unübersichtlich
        if fresh && !on && !ko {
            continue;
        }
        let zt = if ko { number(&d.h.call("keepHeight", &[s.clone()])) } else { 0.0 };
        let z = if ko {
            -t
        } else if mill {
            jmin(0.0, num0(&get(s, "millingDepth")))
        } else {
            -t
        };
        let color = wall_color(d, s, ko, on, light);
        let drill = !d.h.call("isClosed", &[s.clone()]).is_truthy() || get(s, "millingMode").as_string().as_deref() == Some("drill");
        if rust {
            let gk = ["type", "x", "y", "w", "h", "midX", "midY", "closed", "points", "radius"];
            let g = obj(&gk.iter().map(|k| (*k, get(s, k))).collect::<Vec<_>>());
            infos.push(obj(&[
                ("g", g),
                ("c", color.into()),
                ("ko", ko.into()),
                ("zt", zt.into()),
                ("z", z.into()),
                ("drill", drill.into()),
            ]));
            continue;
        }
        let wkey = format!("{color}{ko}");
        let wi = match by.iter().position(|b| b.0 == wkey) {
            Some(i) => i,
            None => {
                by.push((wkey, Mesh::new(), Mesh::new(), rgb(&color), ko));
                order.push((by.len() - 1, false));
                order.push((by.len() - 1, true));
                by.len() - 1
            }
        };
        for p in list(&d.h.call("paths", &[s.clone()])) {
            let pts = list(&get(&p, "pts"));
            points += pts.len() as f64;
            if points > MAX_POINTS {
                break;
            }
            let n = if get(&p, "closed").is_truthy() {
                pts.len()
            } else {
                pts.len().saturating_sub(1)
            };
            let len = pts.len();
            let (_, wall, lines, _, _) = &mut by[wi];
            for i in 0..n {
                let (a, b) = (&pts[i], &pts[(i + 1) % len]);
                let (ax, ay, bx, by_) = (num(a, "x") / MM, num(a, "y") / MM, num(b, "x") / MM, num(b, "y") / MM);
                let l = hypot(bx - ax, by_ - ay);
                let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
                let (nx, ny) = ((by_ - ay) / l, -(bx - ax) / l);
                wall.pos
                    .extend_from_slice(&[ax, ay, z, bx, by_, z, bx, by_, zt, ax, ay, z, bx, by_, zt, ax, ay, zt]);
                for _ in 0..6 {
                    wall.nrm.extend_from_slice(&[nx, ny, 0.0]);
                }
                lines.pos.extend_from_slice(&[ax, ay, z, bx, by_, z]);
                lines.nrm.extend_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
                if ko {
                    lines.pos.extend_from_slice(&[ax, ay, zt, bx, by_, zt]);
                    lines.nrm.extend_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
                }
            }
            // einzelne Punkte (Bohren): senkrechter Strich, damit man die Tiefe sieht
            if drill {
                let b = d.h.call("bounds", &[ja(&[s.clone()])]);
                if b.is_truthy() {
                    let x = (num(&b, "minX") + num(&b, "maxX")) / 2.0 / MM;
                    let y = (num(&b, "minY") + num(&b, "maxY")) / 2.0 / MM;
                    lines.pos.extend_from_slice(&[x, y, 0.0, x, y, z]);
                    lines.nrm.extend_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
                }
            }
        }
    }
    let jaws_of = |pl: &JsValue| -> Vec<[f64; 4]> {
        if !pl.is_truthy() {
            return vec![];
        }
        let j = d.h.call("jaws", &[pl.clone()]);
        if !j.is_truthy() {
            return vec![];
        }
        ["fixed", "moving"]
            .iter()
            .map(|k| {
                let r = get(&j, k);
                [num(&r, "x"), num(&r, "y"), num(&r, "w"), num(&r, "h")]
            })
            .collect()
    };
    let jaws = jaws_of(&place);
    let jaw_z = if place.is_truthy() { num(&place, "jawZ") } else { 0.0 };
    if rust {
        let rk: Array = list(&rack)
            .iter()
            .map(|p| {
                let c = get(p, "color");
                obj(&[
                    ("x", get(p, "x")),
                    ("y", get(p, "y")),
                    ("size", get(p, "size")),
                    ("color", if c.is_truthy() { c } else { "".into() }),
                    ("top", get(p, "top")),
                ])
            })
            .collect();
        let jw: Array = jaws.iter().map(|r| nums(r)).collect();
        let info = obj(&[
            ("t", t.into()),
            ("shapes", ja(&infos)),
            ("jaws", jw.into()),
            ("jaw_z", jaw_z.into()),
            ("rack", rk.into()),
        ]);
        mcall(&gl, "walls", &[info]);
        return;
    }
    for (i, is_lines) in order {
        let (_, wall, lines, color, ko) = &by[i];
        out.push(if is_lines {
            obj(&[
                ("pos", nums(&lines.pos)),
                ("nrm", nums(&lines.nrm)),
                ("color", color.clone()),
                ("lines", true.into()),
                ("alpha", 0.95.into()),
            ])
        } else {
            obj(&[
                ("pos", nums(&wall.pos)),
                ("nrm", nums(&wall.nrm)),
                ("color", color.clone()),
                ("alpha", (if *ko { 0.3 } else { 0.28 }).into()),
            ])
        });
    }
    for r in &jaws {
        out.push(mk_box(
            [r[0], r[1], r[0] + r[2], r[1] + r[3]],
            -t,
            jaw_z,
            nums(&[0.5, 0.53, 0.58]),
            0.8,
        ));
    }
    // Werkzeugreihe: Halter bis zur Oberseite, darauf der Werkzeughalter mit einem Ring in der Werkzeugfarbe (Platz leer: nur Halter)
    for p in list(&rack) {
        let (x, y, size, top) = (num(&p, "x"), num(&p, "y"), num(&p, "size"), num(&p, "top"));
        let r = size / 2.0;
        out.push(mk_box([x - r, y - r, x + r, y + r], -t, -0.05, nums(&[0.36, 0.39, 0.44]), 1.0));
        let c = get(&p, "color");
        if c.is_truthy() {
            out.push(cylinder(x, y, r * 0.62, 0.0, top * 0.3, rgb(&c.as_string().unwrap_or_default())));
            out.push(cylinder(x, y, r * 0.45, 0.0, top, nums(&[0.66, 0.69, 0.74])));
        }
    }
    mcall(&gl, "set", &["walls".into(), ja(&out)]);
}

// ------------------------------------------------------------------ Fräsergebnis aus dem G-Code

/// wird nach Änderungen im Hintergrund neu gerechnet
fn schedule_carve(d: &Dr) {
    if !want_carve(d) {
        let had = d.s.borrow().carve3d.is_truthy();
        if had {
            {
                let mut s = d.s.borrow_mut();
                s.carve3d = JsValue::NULL;
                s.carve_gcode.clear();
                s.block_key.clear();
                s.walls_key.clear();
            }
            d.redraw();
        }
        return;
    }
    let (old, wait) = {
        let s = d.s.borrow();
        (s.carve_timer, s.carve_wait)
    };
    win().clear_timeout_with_handle(old);
    let f = d.run_carve.borrow().clone();
    if let Some(f) = f {
        let id = win()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&f, wait as i32)
            .unwrap_or(0);
        d.s.borrow_mut().carve_timer = id;
    }
}

fn run_carve(d: &Dr) {
    if d.s.borrow().el.is_none() || !want_carve(d) || get(&get(&d.h.0, "live"), "mode").as_string().as_deref() != Some("idle") {
        return;
    }
    let shapes = get(&d.app(), "shapes");
    let key = jss(&ja(&[shapes.clone(), d.h.call("tools", &[])]));
    let my = {
        let mut s = d.s.borrow_mut();
        if key == s.carve_key {
            return;
        }
        s.carve_key = key;
        s.carve_run += 1.0;
        s.carve_run
    };
    if !list(&shapes).iter().any(|s| !d.is_ko(s)) {
        {
            let mut s = d.s.borrow_mut();
            s.carve3d = JsValue::NULL;
            s.carve_gcode.clear();
            s.block_key.clear();
        }
        d.info("");
        d.redraw();
        return;
    }
    let t0 = now();
    let d = d.clone();
    spawn_local(async move {
        let alive = move |d: &D| d.s.borrow().carve_run == my && d.s.borrow().el.is_some();
        let made = Promise::resolve(&d.h.call("gcode", &[shapes]));
        let (g, tools) = match JsFuture::from(made).await {
            Ok(m) if !none(&m) => (get(&m, "gcode"), get(&m, "sectionTools")),
            _ => (JsValue::NULL, Array::new().into()),
        };
        if !alive(&d) {
            return;
        }
        let gtxt = if g.is_truthy() {
            g.as_string().unwrap_or_default()
        } else {
            String::new()
        };
        let gk = gtxt + &jss(&tools);
        if gk == d.s.borrow().carve_gcode {
            return;
        }
        d.info(&d.h.tv("v3d.carving", &[("p", 0.into())]));
        let res = if g.is_truthy() {
            let d2 = d.clone();
            let cb = Closure::<dyn Fn(f64) -> bool>::new(move |f: f64| {
                if !alive(&d2) {
                    return false;
                }
                d2.info(&d2.h.tv("v3d.carving", &[("p", round(f * 100.0).into())]));
                true
            });
            let lines: JsValue = g.unchecked_ref::<JsString>().split("\n").into();
            let p = Promise::resolve(&d.h.call("carve", &[lines, tools, cb.as_ref().clone(), CARVE_CELLS.into()]));
            let r = JsFuture::from(p).await;
            drop(cb);
            match r {
                Ok(v) => v,
                Err(_) => return,
            }
        } else {
            JsValue::NULL
        };
        if !alive(&d) {
            return;
        }
        {
            let mut s = d.s.borrow_mut();
            s.carve3d = res;
            s.carve_gcode = gk;
            s.block_key.clear();
            s.walls_key.clear();
            // große Zeichnung: seltener rechnen
            s.carve_wait = jmin(4000.0, jmax(500.0, (now() - t0) * 2.0));
        }
        d.info("");
        d.redraw();
    });
}

// ------------------------------------------------------------------ Bild

/// Zeichnung mit Griffen, Fang und Vorschau durchsichtig malen und auf die Oberseite legen
fn paint_sheet(d: &D) {
    let st = d.app();
    let (bw, bh) = (d.base.width() as f64, d.base.height() as f64);
    let pad = 0.35;
    let w = jmin(4096.0, round(bw * (1.0 + 2.0 * pad)));
    let h = jmin(4096.0, round((bh - BAR) * (1.0 + 2.0 * pad)));
    let px = round((w - bw) / 2.0);
    let py = round((h - (bh - BAR)) / 2.0);
    let cv = {
        let mut s = d.s.borrow_mut();
        s.sheet_cv
            .get_or_insert_with(|| doc().create_element("canvas").expect("canvas").unchecked_into())
            .clone()
    };
    if cv.width() as f64 != w || cv.height() as f64 != h {
        cv.set_width(w as u32);
        cv.set_height(h as u32);
    }
    let (scale, ox, oy) = (num(&st, "scale"), num(&st, "offsetX"), num(&st, "offsetY"));
    let bed_h = d.bed().1 * MM;
    d.h.call("drawSheet", &[cv.clone().into(), px.into(), py.into(), w.into(), h.into()]);
    let wx = |x: f64| (x - px - ox) / scale / MM;
    let wy = |y: f64| (bed_h - (y - py - oy) / scale) / MM;
    let b = obj(&[
        ("x0", wx(0.0).into()),
        ("x1", wx(w).into()),
        ("y0", wy(h).into()),
        ("y1", wy(0.0).into()),
    ]);
    let gl = d.s.borrow().gl.clone();
    mcall(&gl, "sheet", &[cv.into(), b, 0.03.into()]);
}

/// Ein Bild malen (statt der 2D-Zeichnung, aufgerufen aus main.ts)
fn paint(d: &Dr, ctx: &JsValue, canvas: &JsValue) {
    let (el, gl, rust) = {
        let s = d.s.borrow();
        let Some(el) = s.el.clone() else { return };
        if none(&s.gl) {
            return;
        }
        (el, s.gl.clone(), s.rust)
    };
    let st = d.app();
    let wrote = d.s.borrow().wrote;
    if num(&st, "scale") != wrote[0] || num(&st, "offsetX") != wrote[1] || num(&st, "offsetY") != wrote[2] {
        from2d(d);
    }
    let dpr = jmin(2.0, {
        let r = win().device_pixel_ratio();
        if r == 0.0 || r.is_nan() {
            1.0
        } else {
            r
        }
    });
    let v = d.view();
    let (w, h) = (round(v.w * dpr), round(v.h * dpr));
    if el.width() as f64 != w || el.height() as f64 != h {
        el.set_width(w as u32);
        el.set_height(h as u32);
    }
    let t = thickness(d);
    build_bed(d, t);
    build_block(d, t);
    build_walls(d, t);
    build_body(d);
    // Kamera bewegt sich: das alte Bild der Zeichnung behalten und erst beim Stehenbleiben neu malen
    let cam = d.cam();
    let at = format!("{:?}|{:?}", key_cam(cam), key_view(v));
    let (old_timer, sheet_at) = {
        let s = d.s.borrow();
        (s.sheet_timer, s.sheet_at.clone())
    };
    win().clear_timeout_with_handle(old_timer);
    if at == sheet_at || sheet_at.is_empty() {
        paint_sheet(d);
        d.s.borrow_mut().sheet_at = at;
    } else if let Some(f) = d.sheet_done.borrow().clone() {
        let id = win().set_timeout_with_callback_and_timeout_and_arguments_0(&f, 90).unwrap_or(0);
        d.s.borrow_mut().sheet_timer = id;
    }
    let (bw, bh) = d.bed();
    let light = d.light();
    let bg = if light { [0.89, 0.89, 0.92] } else { [0.06, 0.06, 0.08] };
    let size = jmax(bw, bh);
    if rust {
        mcall(&gl, "draw", &[w.into(), h.into(), cam_js(cam), size.into(), nums(&bg)]);
    } else {
        let m = matrix(cam, v, size);
        mcall(&gl, "draw", &[w.into(), h.into(), Float32Array::from(&m[..]).into(), nums(&bg)]);
    }
    // Tiefen-Griff
    let ui = d.s.borrow().ui.clone();
    if let Some(hd) = ui
        .and_then(|u| u.query_selector("#d3-depth").ok().flatten())
        .map(|e| e.unchecked_into::<HtmlElement>())
    {
        let ds = depth_shapes(d);
        let b = if ds.is_empty() {
            JsValue::NULL
        } else {
            d.h.call("bounds", &[ds.iter().collect::<Array>().into()])
        };
        let z = if ds.is_empty() { 0.0 } else { num0(&get(&ds[0], "millingDepth")) };
        let idle = get(&get(&d.h.0, "live"), "mode").as_string().as_deref() == Some("idle");
        let p = if b.is_truthy() && idle && cam.el < 1.4 {
            project(
                cam,
                v,
                (num(&b, "minX") + num(&b, "maxX")) / 2.0 / MM,
                (num(&b, "minY") + num(&b, "maxY")) / 2.0 / MM,
                z,
            )
        } else {
            None
        };
        style(&hd, "display", if p.is_some() { "" } else { "none" });
        if let Some((x, y)) = p {
            style(&hd, "left", &format!("{}px", js_str(x)));
            style(&hd, "top", &format!("{}px", js_str(y)));
            let len = d.h.call("fmtLenU", &[(-z).into()]).as_string().unwrap_or_default();
            hd.set_text_content(Some(&format!("↕ {len}")));
            hd.set_title(&d.h.t("d3.depthTip"));
        }
    }
    // Statuszeile auf der normalen Zeichenfläche
    let (cw, ch) = (num(canvas, "width"), num(canvas, "height"));
    mcall(ctx, "clearRect", &[0.into(), (ch - BAR).into(), cw.into(), BAR.into()]);
    d.h.call("statusBar", &[ctx.clone(), canvas.clone()]);
    schedule_carve(d);
}

/// Die Kamera-Rechnung (vorher tests/design3d.test.ts mit dem Zwilling design3dMath.ts)
#[cfg(test)]
mod tests {
    use super::*;

    const V: View = View { w: 800.0, h: 600.0 };
    fn cams() -> [Cam; 3] {
        [
            Cam { tx: 150.0, ty: 100.0, dist: 400.0, yaw: 0.0, el: MAX_EL },
            Cam { tx: 10.0, ty: -20.0, dist: 300.0, yaw: -0.45, el: 0.75 },
            Cam { tx: 0.0, ty: 0.0, dist: 900.0, yaw: 2.2, el: 0.3 },
        ]
    }
    fn near(a: f64, b: f64, e: f64) {
        assert!((a - b).abs() < e, "{a} != {b}");
    }

    #[test]
    fn screen_to_plane_and_back_hits_the_same_pixel() {
        for c in cams() {
            for (x, y) in [(400.0, 300.0), (120.0, 520.0), (700.0, 420.0)] {
                for z in [0.0, -12.0] {
                    let Some(p) = on_plane(c, V, x, y, z) else { continue };
                    let q = project(c, V, p.0, p.1, z).unwrap();
                    near(q.0, x, 1e-4);
                    near(q.1, y, 1e-4);
                }
            }
        }
    }

    #[test]
    fn matrix_matches_project() {
        for c in cams() {
            let m = matrix(c, V, 500.0);
            let p = [c.tx + 37.0, c.ty - 21.0, -8.0, 1.0];
            let o: Vec<f64> = (0..4).map(|r| (0..4).map(|k| m[k * 4 + r] as f64 * p[k]).sum()).collect();
            let q = project(c, V, p[0], p[1], p[2]).unwrap();
            near((o[0] / o[3] + 1.0) / 2.0 * V.w, q.0, 0.01);
            near((1.0 - o[1] / o[3]) / 2.0 * V.h, q.1, 0.01);
        }
    }

    #[test]
    fn from_above_right_is_plus_x_up_is_plus_y() {
        let c = cams()[0];
        let k = px_per_mm(c, V);
        let q = project(c, V, c.tx + 10.0, c.ty + 20.0, 0.0).unwrap();
        near(q.0, 400.0 + 10.0 * k, 1e-3);
        near(q.1, 300.0 - 20.0 * k, 1e-3);
        near(dist_for(k, V), c.dist, 1e-6);
    }

    #[test]
    fn tilted_deeper_is_lower_and_nothing_above_the_horizon() {
        let c = cams()[1];
        assert!(project(c, V, c.tx, c.ty, -20.0).unwrap().1 > project(c, V, c.tx, c.ty, 0.0).unwrap().1);
        assert_eq!(on_plane(Cam { el: MIN_EL, ..c }, V, 400.0, 0.0, 0.0), None);
    }

    #[test]
    fn zoom_keeps_the_point_under_the_mouse_and_camera_limits() {
        for c in cams() {
            let p = on_plane(c, V, 500.0, 450.0, 0.0).unwrap();
            let n = zoom_at(c, Some(p), 0.5);
            let q = project(n, V, p.0, p.1, 0.0).unwrap();
            near(q.0, 500.0, 1e-3);
            near(q.1, 450.0, 1e-3);
        }
        assert_eq!(clamp_cam(Cam { el: 9.0, ..cams()[0] }).el, MAX_EL);
        assert_eq!(clamp_cam(Cam { el: -9.0, ..cams()[0] }).el, MIN_EL);
    }

    #[test]
    fn drag_depth_down_is_deeper_never_above_zero_rounded() {
        let c = cams()[1];
        let k = px_per_mm(c, V) * cos(c.el);
        near(drag_depth(c, V, -2.0, 3.0 * k, 300.0, 0.1), -5.0, 0.051);
        assert_eq!(drag_depth(c, V, -2.0, -50.0 * k, 300.0, 0.1), 0.0);
        assert_eq!(drag_depth(c, V, -2.0, 1e6, 300.0, 0.1), -300.0);
        assert!(drag_depth(cams()[0], V, -2.0, 10.0, 300.0, 0.1).is_finite());
    }

    #[test]
    fn frame_around_the_carved_piece_adds_up() {
        let (o, i) = ([0.0, 0.0, 100.0, 60.0], [20.0, 10.0, 50.0, 40.0]);
        let a = |r: &[f64; 4]| (r[2] - r[0]) * (r[3] - r[1]);
        near(frame_rects(o, i).iter().map(a).sum(), a(&o) - a(&i), 1e-6);
        assert_eq!(frame_rects(o, [200.0, 0.0, 300.0, 10.0]), vec![o]);
        assert_eq!(frame_rects(o, [-5.0, -5.0, 105.0, 65.0]).len(), 0);
    }

    #[test]
    fn crop_grid_range() {
        let g = [4.0, 3.0, 0.0, 0.0, 1.0];
        // Spalten 1..3, Zeilen 1..3 -> 2 × 2, Werte 5, 6, 9, 10 (crop_grid schneidet genau diese aus)
        assert_eq!(crop_range(g, [1.0, 1.0, 3.0, 3.0]), Some([1.0, 3.0, 1.0, 3.0]));
        assert_eq!(crop_range(g, [50.0, 0.0, 60.0, 3.0]), None);
        // alles: ganzes Raster (crop_grid gibt dann das Raster selbst zurück)
        assert_eq!(crop_range(g, [-9.0, -9.0, 9.0, 9.0]), Some([0.0, 4.0, 0.0, 3.0]));
    }
}
