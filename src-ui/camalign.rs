//! KAMERA AUSRICHTEN ALS RUST-FENSTER (Schalter „Rust“) – derselbe Assistent wie src/camera/cameraAlign.ts (Kennungen,
//! Klassen, Texte), dort bleibt die alte Fassung als Ersatz.
//!
//!  1. Linse: Regler k1, bis gerade Kanten im Bild gerade sind (Hilfslinien einblendbar).
//!  2. Punkte: 4 bekannte Punkte anklicken – Laser-Kreuze (15 % vom Rand) oder eigene Punkte mit Koordinaten.
//!     Punkte lassen sich ziehen, die Lupe hilft.
//!  3. Prüfen: entzerrtes Bild mit 50-mm-Raster und Sollpunkten, dann speichern.
//!
//! Rust hält den Zustand, baut das Fenster (Leptos), malt Bild, Hilfslinien, Punkte und Lupe und rechnet Ziehen und
//! Treffen. Die Mathematik ist cameramath.rs (Homographie, Viereck-Prüfung, Kreuz-Positionen, G-Code der Kreuze) – genau
//! die, die schon bisher das Speichern und Brennen rechnete. Das Standbild und das Entzerren kommen aus camtech.rs und
//! camwarp.rs.
//! Brennen der Kreuze bleibt wie bisher: Rückfrage, G-Code aus cameramath.rs, dann lädt und startet ihn das Programm
//! (host.burn → loadGcodeFromText + startStreaming in machineStream.ts); Zustand der Maschine über host.machine().
use crate::cameramath as cm;
use crate::camtech::{self, field, jnum, js_str, t, tv, Frame};
use crate::camwarp::{WarpOptions, Warper};
use crate::dlg;
use crate::jsmath::{js_num, js_round, to_fixed};
use js_sys::{Promise, Reflect};
use leptos::html::{Canvas, Input};
use leptos::prelude::*;
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{CanvasRenderingContext2d as Ctx, HtmlCanvasElement};

const SLOT: &str = "camalign";
const KEY_MARK: &str = "cnc_craft_camera_marks";

type P = [f64; 2];

/// Zustand des offenen Assistenten (wie die Variablen in openAlignWizard)
struct St {
    frame: Option<Frame>,
    step: u8,
    k1: f64,
    grid: bool,
    /// Methode: Laser-Kreuze (sonst eigene Punkte)
    laser: bool,
    /// Leistung, Tempo, Größe der Kreuze – wie angezeigt (Text, so wie gemerkt)
    mark: [String; 3],
    laser_pts: [P; 4],
    manual_pts: [P; 4],
    /// angeklickte Punkte, normiert und unverzerrt
    clicks: [Option<P>; 4],
    dragging: i32,
    bed: (f64, f64),
    rot180: bool,
    mirror: bool,
}

#[derive(Clone, Copy)]
struct Ui {
    /// „renderBody“: Seitenleiste neu
    rev: RwSignal<u32>,
    k1: RwSignal<f64>,
    empty: RwSignal<(bool, String)>,
    canvas: NodeRef<Canvas>,
    loupe: NodeRef<Canvas>,
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// eine Entzerrung für Assistent und Material-Erkennung (bleibt – keine neue Grafikkarten-Fläche je Öffnen)
    static WARPER: RefCell<Option<Rc<Warper>>> = const { RefCell::new(None) };
    /// zählt das Öffnen: ein Bild, das nach dem Schließen/Neuöffnen kommt, wird verworfen
    static GEN: Cell<u32> = const { Cell::new(0) };
    static RESIZE: RefCell<Option<Closure<dyn FnMut()>>> = const { RefCell::new(None) };
}

/// kurz an den Zustand (nie während eines Aufrufs ins Programm halten)
fn st<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    ST.with(|s| s.borrow_mut().as_mut().map(f))
}
fn ui() -> Option<Ui> {
    UI.with(|u| *u.borrow())
}
fn bump() {
    if let Some(u) = ui() {
        u.rev.update(|r| *r += 1);
    }
}
/// Seitenleiste neu und danach malen (wie „renderBody(); draw()“): Leptos baut die Leiste gleich nach diesem Aufruf
/// neu; ist das Fenster schmal, liegt die Leiste unter dem Bild und ändert dessen Platz – also erst danach messen
fn bump_draw() {
    bump();
    spawn_local(async { draw() });
}
fn corner(i: usize) -> String {
    t(&format!("camw.corner.{i}"))
}

// ---------------------------------------------------------------------
// Rechnung (ohne Fenster)
// ---------------------------------------------------------------------

fn bed_pts(s: &St) -> [P; 4] {
    if s.laser {
        s.laser_pts
    } else {
        s.manual_pts
    }
}
fn next_index(c: &[Option<P>; 4]) -> i32 {
    c.iter().position(|c| c.is_none()).map_or(-1, |i| i as i32)
}
fn all_clicks(c: &[Option<P>; 4]) -> Option<[P; 4]> {
    Some([c[0]?, c[1]?, c[2]?, c[3]?])
}
/// Abbildung Bett-mm → Klicks (nur zum Zeichnen und Prüfen); None = noch nicht alle Punkte oder unbrauchbar
fn current_h(s: &St) -> Option<Vec<f64>> {
    cm::homography(&bed_pts(s), &all_clicks(&s.clicks)?)
}
/// Größe des Bilds im Fenster (wie fitCanvas): Seitenverhältnis von Bild bzw. Bett, 8 px Rand
fn fit(box_w: f64, box_h: f64, ar: f64) -> (u32, u32) {
    let mut w = box_w - 16.0;
    let mut h = w / ar;
    if h > box_h - 16.0 {
        h = box_h - 16.0;
        w = h * ar;
    }
    let px = |v: f64| {
        let r = js_round(v);
        if r.is_nan() {
            0
        } else {
            r.max(10.0) as u32
        }
    };
    (px(w), px(h))
}
/// Ausgabegröße der Bett-Ansicht (lange Seite 1400)
fn bed_out(bw: f64, bh: f64) -> (u32, u32) {
    let long = 1400.0;
    if bw >= bh {
        (long as u32, js_round(long * bh / bw) as u32)
    } else {
        (js_round(long * bw / bh) as u32, long as u32)
    }
}
/// Math.hypot für zwei Zahlen (NaN bleibt NaN)
fn hypot(a: f64, b: f64) -> f64 {
    a.hypot(b)
}
/// Nächster Punkt unter dem Zeiger (u, v im Bild 0…1, Bild w×h px), höchstens 16 px weit; -1 = keiner
fn hit(clicks: &[Option<P>; 4], ar: f64, u: f64, v: f64, w: f64, h: f64) -> i32 {
    let mut best = -1;
    let mut bd = 16.0;
    for (i, c) in clicks.iter().enumerate() {
        let Some(c) = c else { continue };
        let [cu, cv] = cm::from_norm(c[0], c[1], ar);
        let d = hypot((cu - u) * w, (cv - v) * h);
        if d < bd {
            bd = d;
            best = i as i32;
        }
    }
    best
}
/// Lage der Lupe im Bildbereich (links, oben): rechts oberhalb des Zeigers, am Rand auf die andere Seite
fn loupe_pos(px: f64, py: f64, host_w: f64, size: f64) -> (f64, f64) {
    let mut lx = px + 24.0;
    let mut ly = py - size - 12.0;
    if lx + size > host_w {
        lx = px - size - 24.0;
    }
    if ly < 0.0 {
        ly = py + 24.0;
    }
    (lx, ly)
}
/// größter Abstand der Rückprobe zu den Klicks (NaN, wenn eine Zahl fehlt – wie Math.max)
fn back_error(back: &[P], dst: &[P; 4]) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for (b, d) in back.iter().zip(dst) {
        let e = hypot(b[0] - d[0], b[1] - d[1]);
        if e.is_nan() {
            return f64::NAN;
        }
        m = m.max(e);
    }
    m
}

// ---------------------------------------------------------------------
// Malen
// ---------------------------------------------------------------------

pub(crate) fn warper() -> Option<Rc<Warper>> {
    if let Some(w) = WARPER.with(|w| w.borrow().clone()) {
        return Some(w);
    }
    let w = Rc::new(Warper::new().ok()?);
    WARPER.with(|x| *x.borrow_mut() = Some(w.clone()));
    Some(w)
}
pub(crate) fn ctx2d(c: &HtmlCanvasElement) -> Option<Ctx> {
    c.get_context("2d").ok()??.dyn_into().ok()
}

fn marker(m: &Ctx, x: f64, y: f64, n: usize, active: bool, color: &str) {
    let cross = || {
        m.begin_path();
        m.move_to(x - 14.0, y);
        m.line_to(x + 14.0, y);
        m.move_to(x, y - 14.0);
        m.line_to(x, y + 14.0);
        m.stroke();
    };
    m.save();
    m.set_stroke_style_str("rgba(0,0,0,0.7)");
    m.set_line_width(4.0);
    cross();
    m.set_stroke_style_str(if active { "#ffffff" } else { color });
    m.set_line_width(2.0);
    cross();
    m.begin_path();
    let _ = m.arc(x, y, 9.0, 0.0, PI * 2.0);
    m.stroke();
    m.set_font("bold 13px sans-serif");
    m.set_fill_style_str("#000");
    let _ = m.fill_text(&n.to_string(), x + 12.0, y - 9.0);
    m.set_fill_style_str(if active { "#fff" } else { color });
    let _ = m.fill_text(&n.to_string(), x + 11.0, y - 10.0);
    m.restore();
}

/// Bild neu malen (wie draw() im Assistenten)
fn draw() {
    let Some(u) = ui() else { return };
    let Some(canvas) = u.canvas.get_untracked() else {
        return;
    };
    let canvas: HtmlCanvasElement = canvas;
    let Some((frame, step, k1, grid, bed, rot180, mirror, clicks, pts, h)) = st(|s| {
        (
            s.frame.clone(),
            s.step,
            s.k1,
            s.grid,
            s.bed,
            s.rot180,
            s.mirror,
            s.clicks,
            bed_pts(s),
            if s.step == 3 { current_h(s) } else { None },
        )
    }) else {
        return;
    };
    // Größe (fitCanvas)
    let r = canvas
        .parent_element()
        .map(|p| p.get_bounding_client_rect());
    let Some(f) = frame else {
        canvas.set_width(10);
        canvas.set_height(10);
        if let Some(g) = ctx2d(&canvas) {
            g.clear_rect(0.0, 0.0, 10.0, 10.0);
        }
        let k = if camtech::camera_has_source() {
            "camw.noImage"
        } else {
            "camw.noSource"
        };
        u.empty.set((true, t(k)));
        return;
    };
    let ar = if step == 3 { bed.0 / bed.1 } else { f.w / f.h };
    let (cw, ch) = r.map_or((10, 10), |r| fit(r.width(), r.height(), ar));
    canvas.set_width(cw);
    canvas.set_height(ch);
    let Some(g) = ctx2d(&canvas) else { return };
    u.empty.update(|e| e.0 = false);
    let (w, hh) = (cw as f64, ch as f64);
    g.clear_rect(0.0, 0.0, w, hh);
    let Some(wp) = warper() else { return };
    if step < 3 {
        let out_w = f.w.min(1600.0);
        let out_h = js_round(out_w * f.h / f.w);
        let o = WarpOptions {
            bed: false,
            k1,
            rot180,
            mirror,
            h: None,
            bed_w: 0.0,
            bed_h: 0.0,
            out_w: out_w as u32,
            out_h: out_h as u32,
        };
        wp.render(&f.src, f.w, f.h, &o);
        let _ = g.draw_image_with_html_canvas_element_and_dw_and_dh(&wp.canvas, 0.0, 0.0, w, hh);
        if step == 1 && grid {
            g.set_stroke_style_str("rgba(0, 220, 255, 0.55)");
            g.set_line_width(1.0);
            g.begin_path();
            for i in 1..8 {
                let x = js_round(w * i as f64 / 8.0) + 0.5;
                g.move_to(x, 0.0);
                g.line_to(x, hh);
            }
            for i in 1..6 {
                let y = js_round(hh * i as f64 / 6.0) + 0.5;
                g.move_to(0.0, y);
                g.line_to(w, y);
            }
            g.stroke();
        }
        if step == 2 {
            let ar = f.w / f.h;
            let n = next_index(&clicks);
            for (i, c) in clicks.iter().enumerate() {
                let Some(c) = c else { continue };
                let [u, v] = cm::from_norm(c[0], c[1], ar);
                marker(&g, u * w, v * hh, i + 1, i as i32 == n, "#ffb547");
            }
        }
    } else {
        let Some(h) = h else { return };
        let (bw, bh) = bed;
        let (out_w, out_h) = bed_out(bw, bh);
        let mut m = [0.0; 9];
        m.copy_from_slice(&h[..9]);
        let o = WarpOptions {
            bed: true,
            k1,
            rot180,
            mirror,
            h: Some(m),
            bed_w: bw,
            bed_h: bh,
            out_w,
            out_h,
        };
        wp.render(&f.src, f.w, f.h, &o);
        g.set_fill_style_str("#16161c");
        g.fill_rect(0.0, 0.0, w, hh);
        let _ = g.draw_image_with_html_canvas_element_and_dw_and_dh(&wp.canvas, 0.0, 0.0, w, hh);
        // 50-mm-Raster + Sollpunkte
        let sx = |x: f64| x / bw * w;
        let sy = |y: f64| hh - y / bh * hh;
        g.set_stroke_style_str("rgba(0, 220, 255, 0.45)");
        g.set_line_width(1.0);
        g.begin_path();
        let mut x = 50.0;
        while x < bw {
            g.move_to(sx(x) + 0.5, 0.0);
            g.line_to(sx(x) + 0.5, hh);
            x += 50.0;
        }
        let mut y = 50.0;
        while y < bh {
            g.move_to(0.0, sy(y) + 0.5);
            g.line_to(w, sy(y) + 0.5);
            y += 50.0;
        }
        g.stroke();
        g.set_stroke_style_str("#ff4d4d");
        g.set_line_width(2.0);
        g.stroke_rect(1.0, 1.0, w - 2.0, hh - 2.0);
        for (i, [x, y]) in pts.iter().enumerate() {
            marker(&g, sx(*x), sy(*y), i + 1, false, "#34d17b");
        }
    }
}

/// clientX/clientY als Zahl (Zeiger-Ereignisse haben Bruchteile)
fn client(ev: &web_sys::PointerEvent) -> (f64, f64) {
    let g = |k: &str| {
        Reflect::get(ev, &k.into())
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
    };
    (g("clientX"), g("clientY"))
}
/// Zeiger → Bild (0…1), None = außerhalb
fn to_image(c: &HtmlCanvasElement, ev: &web_sys::PointerEvent) -> Option<P> {
    let r = c.get_bounding_client_rect();
    let (x, y) = client(ev);
    let u = (x - r.left()) / r.width();
    let v = (y - r.top()) / r.height();
    if u < 0.0 || v < 0.0 || u > 1.0 || v > 1.0 {
        return None;
    }
    Some([u, v])
}
fn hide_loupe() {
    if let Some(l) = ui().and_then(|u| u.loupe.get_untracked()) {
        let _ = l
            .unchecked_ref::<web_sys::HtmlElement>()
            .style()
            .set_property("display", "none");
    }
}
/// Lupe: 4-fach vergrößert um den Zeiger
fn show_loupe(c: &HtmlCanvasElement, ev: &web_sys::PointerEvent) {
    let Some(l) = ui().and_then(|u| u.loupe.get_untracked()) else {
        return;
    };
    let r = c.get_bounding_client_rect();
    let (size, zoom) = (140.0, 4.0);
    l.set_width(140);
    l.set_height(140);
    let Some(lg) = ctx2d(&l) else { return };
    let (ex, ey) = client(ev);
    let cx = (ex - r.left()) * c.width() as f64 / r.width();
    let cy = (ey - r.top()) * c.height() as f64 / r.height();
    lg.set_image_smoothing_enabled(false);
    lg.set_fill_style_str("#000");
    lg.fill_rect(0.0, 0.0, size, size);
    let s = size / zoom;
    let _ = lg.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
        c,
        cx - s / 2.0,
        cy - s / 2.0,
        s,
        s,
        0.0,
        0.0,
        size,
        size,
    );
    lg.set_stroke_style_str("#fff");
    lg.set_line_width(1.0);
    lg.begin_path();
    lg.move_to(size / 2.0, 0.0);
    lg.line_to(size / 2.0, size);
    lg.move_to(0.0, size / 2.0);
    lg.line_to(size, size / 2.0);
    lg.stroke();
    let Some(host) = c.parent_element().map(|p| p.get_bounding_client_rect()) else {
        return;
    };
    let (lx, ly) = loupe_pos(ex - host.left(), ey - host.top(), host.width(), size);
    let st = l.unchecked_ref::<web_sys::HtmlElement>().style();
    let _ = st.set_property("left", &format!("{}px", js_num(lx)));
    let _ = st.set_property("top", &format!("{}px", js_num(ly)));
    let _ = st.set_property("display", "block");
}

// ---------------------------------------------------------------------
// Bedienung
// ---------------------------------------------------------------------

fn gen() -> u32 {
    GEN.with(|g| g.get())
}

/// neues Standbild holen (Knopf „Neues Bild“ und beim Öffnen)
async fn grab() {
    let g = gen();
    let Some(u) = ui() else { return };
    u.empty.set((true, t("camw.loading")));
    let f = camtech::grab_still().await;
    if gen() != g || ui().is_none() {
        return;
    }
    st(|s| s.frame = f);
    draw();
    bump();
}

fn pointer_down(ev: web_sys::PointerEvent) {
    let Some(c) = ui().and_then(|u| u.canvas.get_untracked()) else {
        return;
    };
    let Some((step, ar)) = st(|s| (s.step, s.frame.as_ref().map(|f| f.w / f.h))) else {
        return;
    };
    let (2, Some(ar)) = (step, ar) else { return };
    let Some([u, v]) = to_image(&c, &ev) else {
        return;
    };
    let r = c.get_bounding_client_rect();
    let ok = st(|s| {
        let h = hit(&s.clicks, ar, u, v, r.width(), r.height());
        if h >= 0 {
            s.dragging = h;
        } else {
            let n = next_index(&s.clicks);
            if n < 0 {
                return false;
            }
            s.clicks[n as usize] = Some(cm::to_norm(u, v, ar));
            s.dragging = n;
        }
        true
    });
    if ok != Some(true) {
        return;
    }
    let _ = c.set_pointer_capture(ev.pointer_id());
    draw();
    bump();
}

fn pointer_move(ev: web_sys::PointerEvent) {
    let Some(c) = ui().and_then(|u| u.canvas.get_untracked()) else {
        return;
    };
    let Some((step, ar)) = st(|s| (s.step, s.frame.as_ref().map(|f| f.w / f.h))) else {
        return;
    };
    let (2, Some(ar)) = (step, ar) else {
        hide_loupe();
        return;
    };
    let Some([u, v]) = to_image(&c, &ev) else {
        hide_loupe();
        return;
    };
    let moved = st(|s| {
        if s.dragging >= 0 {
            s.clicks[s.dragging as usize] = Some(cm::to_norm(u, v, ar));
            true
        } else {
            false
        }
    });
    if moved == Some(true) {
        draw();
    }
    show_loupe(&c, &ev);
}

fn pointer_up() {
    let was = st(|s| std::mem::replace(&mut s.dragging, -1));
    if was.is_some_and(|d| d >= 0) {
        bump();
    }
}

fn clear_clicks() {
    st(|s| s.clicks = [None; 4]);
}

/// Feldwert (value) eines Elements
fn value_of(id: &str) -> String {
    camtech::document()
        .get_element_by_id(id)
        .and_then(|e| Reflect::get(&e, &"value".into()).ok())
        .map(|v| js_str(&v))
        .unwrap_or_default()
}
/// parseFloat(s) || d
fn num_or(s: &str, d: f64) -> f64 {
    let n = js_sys::parse_float(s);
    if n != 0.0 && !n.is_nan() {
        n
    } else {
        d
    }
}
fn alert(k: &str) {
    let _ = camtech::window().alert_with_message(&t(k));
}

/// Kreuze lasern: Werte merken, Rückfrage, G-Code (cameramath.rs) und an das Programm zum Laden und Starten
async fn burn() {
    let (p, sp, sz) = (
        num_or(&value_of("cw-pw"), 8.0),
        num_or(&value_of("cw-sp"), 1500.0),
        num_or(&value_of("cw-sz"), 10.0),
    );
    st(|s| s.mark = [js_num(p), js_num(sp), js_num(sz)]);
    if let Ok(Some(ls)) = camtech::window().local_storage() {
        let _ = ls.set_item(
            KEY_MARK,
            &format!(
                "{{\"power\":{},\"speed\":{},\"size\":{}}}",
                json_num(p),
                json_num(sp),
                json_num(sz)
            ),
        );
    }
    let ask = tv("camw.burnConfirm", &[("p", js_num(p))]);
    if !camtech::window()
        .confirm_with_message(&ask)
        .unwrap_or(false)
    {
        return;
    }
    // nur Rust schreibt den G-Code der Kreuze (cameramath.rs); ohne brauchbare Werte wird nichts gebrannt
    let m = camtech::host_call("machine", &[]).unwrap_or(JsValue::UNDEFINED);
    let s_max = field(&m, "sMax").as_f64();
    let dynamic = field(&m, "dynamic").as_bool();
    let Some(pts) = st(|s| s.laser_pts) else {
        return;
    };
    let code = match (s_max, dynamic) {
        (Some(s_max), Some(dynamic)) if [p, sp, sz, s_max].iter().all(|v| v.is_finite()) => {
            cm::mark_gcode(&pts, p, sp, sz, s_max, dynamic)
        }
        _ => String::new(),
    };
    if code.trim().is_empty() {
        alert("camw.noRust");
        return;
    }
    let Ok(r) = camtech::host_call("burn", &[code.into()]) else {
        return;
    };
    let ok = match r.dyn_into::<Promise>() {
        Ok(p) => JsFuture::from(p)
            .await
            .map(|v| v.is_truthy())
            .unwrap_or(false),
        Err(v) => v.is_truthy(),
    };
    if ok {
        camtech::log(&t("camw.burnStarted"));
    }
}
/// Zahl wie JSON.stringify (NaN/Unendlich → null)
fn json_num(v: f64) -> String {
    if v.is_finite() {
        js_num(v)
    } else {
        "null".into()
    }
}

fn back() {
    st(|s| s.step = (s.step.max(2)) - 1);
    bump_draw();
}

fn next() {
    let Some(step) = st(|s| s.step) else { return };
    if step == 1 {
        st(|s| s.step = 2);
        bump_draw();
        return;
    }
    if step == 2 {
        let ok = st(|s| {
            let Some(c) = all_clicks(&s.clicks) else {
                return false;
            };
            cm::good_quad(&c) && cm::good_quad(&bed_pts(s)) && current_h(s).is_some()
        });
        if ok != Some(true) {
            alert("camw.badPoints");
            return;
        }
        st(|s| s.step = 3);
        bump_draw();
        return;
    }
    // Speichern: Abbildung und Rückprobe rechnet cameramath.rs
    let Some(Some((pts, dst, fr, k1))) = st(|s| {
        current_h(s)?;
        Some((bed_pts(s), all_clicks(&s.clicks)?, s.frame.clone()?, s.k1))
    }) else {
        return;
    };
    let finite = |a: &[P; 4]| a.iter().all(|p| p[0].is_finite() && p[1].is_finite());
    if !finite(&pts) || !finite(&dst) {
        alert("camw.noRust");
        return;
    }
    let Some(h) = cm::homography(&pts, &dst) else {
        alert("camw.badPoints");
        return;
    };
    let back: Vec<P> = pts.iter().map(|&[x, y]| cm::apply_h(&h, x, y)).collect();
    if !(back_error(&back, &dst) < 1e-3) {
        alert("camw.badPoints");
        return;
    }
    let c = js_sys::Object::new();
    let set = |o: &js_sys::Object, k: &str, v: JsValue| {
        let _ = Reflect::set(o, &k.into(), &v);
    };
    set(&c, "k1", k1.into());
    set(
        &c,
        "H",
        h.iter()
            .map(|v| JsValue::from_f64(*v))
            .collect::<js_sys::Array>()
            .into(),
    );
    set(&c, "srcW", fr.w.into());
    set(&c, "srcH", fr.h.into());
    set(&c, "date", js_sys::Date::new_0().to_iso_string().into());
    let list = js_sys::Array::new();
    for i in 0..4 {
        let p = js_sys::Object::new();
        set(&p, "nx", dst[i][0].into());
        set(&p, "ny", dst[i][1].into());
        set(&p, "x", pts[i][0].into());
        set(&p, "y", pts[i][1].into());
        list.push(&p);
    }
    set(&c, "pts", list.into());
    // wie onSave in camera.ts: merken, Status, Bild auf der Arbeitsfläche an
    camtech::set("calib", &c);
    camtech::set("k1", &k1.into());
    camtech::save_cam();
    camtech::status(camtech::calib_text(), false);
    camtech::set_overlay(true);
    camtech::log(&t("camw.saved"));
    close();
}

fn close() {
    ST.with(|s| *s.borrow_mut() = None);
    UI.with(|u| *u.borrow_mut() = None);
    GEN.with(|g| g.set(g.get() + 1));
    if let Some(cb) = RESIZE.with(|r| r.borrow_mut().take()) {
        let _ = camtech::window()
            .remove_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
    }
    dlg::close_slot(SLOT);
}

// ---------------------------------------------------------------------
// Seitenleiste
// ---------------------------------------------------------------------

fn body() -> AnyView {
    let Some(u) = ui() else { return ().into_any() };
    let Some((step, k1, grid, laser, mark, pts, clicks, h_ok)) = st(|s| {
        (
            s.step,
            s.k1,
            s.grid,
            s.laser,
            s.mark.clone(),
            bed_pts(s),
            s.clicks,
            s.step == 3 && current_h(s).is_some(),
        )
    }) else {
        return ().into_any();
    };
    if step == 1 {
        let k1in = NodeRef::<Input>::new();
        return view! {
            <p>{t("camw.s1Text")}</p>
            <label class="cw-row"><span>{t("camw.k1")}</span>
                <input id="cw-k1" type="range" min="-0.6" max="0.4" step="0.005" value=js_num(k1) node_ref=k1in
                    on:input=move |ev| {
                        let k = js_sys::parse_float(&event_target_value(&ev));
                        st(|s| { s.k1 = k; s.clicks = [None; 4]; });
                        u.k1.set(k);
                        draw();
                    }/>
                <b id="cw-k1v">{move || to_fixed(u.k1.get(), 3)}</b></label>
            <div class="cw-inline">
                <button id="cw-k1-0" class="btn-secondary" on:click=move |_| {
                    st(|s| s.k1 = 0.0);
                    if let Some(el) = k1in.get_untracked() { el.set_value("0"); }
                    u.k1.set(0.0);
                    clear_clicks();
                    draw();
                }>{t("camw.k1Reset")}</button>
                <label class="cw-check"><input id="cw-grid" type="checkbox" checked=grid
                    on:change=move |ev| { let on = event_target_checked(&ev); st(|s| s.grid = on); draw(); }/>" "{t("camw.grid")}</label>
            </div>
            <button id="cw-grab" class="btn-secondary" on:click=move |_| spawn_local(grab())>"📷 "{t("camw.newImage")}</button>
            <p class="cw-hint">{t("camw.s1Hint")}</p>
        }
        .into_any();
    }
    if step == 2 {
        let n = next_index(&clicks);
        let m = camtech::host_call("machine", &[]).unwrap_or(JsValue::UNDEFINED);
        let mode_laser = field(&m, "mode").as_string().as_deref() == Some("laser");
        let connected = field(&m, "connected").is_truthy();
        let running = field(&m, "running").is_truthy();
        let laser_ok = mode_laser && connected && !running;
        let warn = if !mode_laser {
            "camw.needLaserMode"
        } else if running {
            "camw.jobRunning"
        } else {
            "camw.needConnect"
        };
        let pick = move |l: bool| {
            st(|s| s.laser = l);
            bump_draw();
        };
        let method = if laser {
            view! {
                <p>{t("camw.laserText")}</p>
                <div class="cw-grid3">
                    <label>{t("laser.power")}<span class="dlg-num"><input id="cw-pw" type="number" min="1" max="100" step="1" value=mark[0].clone()/><em>"%"</em></span></label>
                    <label>{t("laser.speed")}<span class="dlg-num"><input id="cw-sp" type="number" min="100" step="100" value=mark[1].clone()/><em>"mm/min"</em></span></label>
                    <label>{t("camw.size")}<span class="dlg-num"><input id="cw-sz" type="number" min="2" max="40" step="1" value=mark[2].clone()/><em>"mm"</em></span></label>
                </div>
                <button id="cw-burn" class="btn-secondary" disabled=!laser_ok on:click=move |_| spawn_local(burn())>"🔥 "{t("camw.burn")}</button>
                {(!laser_ok).then(|| view! { <p class="cw-hint warn">{t(warn)}</p> })}
            }
            .into_any()
        } else {
            view! { <p>{t("camw.manualText")}</p> }.into_any()
        };
        let rows = (0..4usize)
            .map(|i| {
                let [x, y] = pts[i];
                let cls = format!(
                    "cw-pt{}{}",
                    if i as i32 == n { " next" } else { "" },
                    if clicks[i].is_some() { " done" } else { "" }
                );
                let coord = if laser {
                    view! { <em>{format!("X {} · Y {}", js_num(x), js_num(y))}</em> }.into_any()
                } else {
                    let set = move |c: usize, v: String| {
                        let n = js_sys::parse_float(&v);
                        st(|s| s.manual_pts[i][c] = if n.is_nan() { 0.0 } else { n });
                    };
                    view! {
                        <input type="number" data-i=i data-c="0" value=js_num(x) step="1" on:change=move |ev| set(0, event_target_value(&ev))/>
                        <input type="number" data-i=i data-c="1" value=js_num(y) step="1" on:change=move |ev| set(1, event_target_value(&ev))/>
                    }
                    .into_any()
                };
                view! {
                    <div class=cls>
                        <b>{i + 1}</b><span>{corner(i)}</span>
                        {coord}
                        <span class="cw-ok">{if clicks[i].is_some() { "✔" } else { "" }}</span>
                    </div>
                }
            })
            .collect_view();
        let hint = if n >= 0 {
            let p = pts[n as usize];
            tv(
                "camw.clickNext",
                &[
                    ("n", (n + 1).to_string()),
                    ("name", corner(n as usize)),
                    ("x", js_num(p[0])),
                    ("y", js_num(p[1])),
                ],
            )
        } else {
            t("camw.allSet")
        };
        return view! {
            <div class="cw-methods">
                <label><input type="radio" name="cw-m" value="laser" checked=laser on:change=move |_| pick(true)/>" 🔥 "{t("camw.mLaser")}</label>
                <label><input type="radio" name="cw-m" value="manual" checked=!laser on:change=move |_| pick(false)/>" ✋ "{t("camw.mManual")}</label>
            </div>
            {method}
            <div class="cw-pts">{rows}</div>
            <p class="cw-hint">{hint}</p>
            <div class="cw-inline">
                <button id="cw-grab" class="btn-secondary" on:click=move |_| spawn_local(grab())>"📷 "{t("camw.newImage")}</button>
                <button id="cw-reset" class="btn-secondary" on:click=move |_| { clear_clicks(); draw(); bump(); }>"↺ "{t("camw.resetPts")}</button>
            </div>
        }
        .into_any();
    }
    view! {
        <p>{t("camw.s3Text")}</p>
        {(!h_ok).then(|| view! { <p class="cw-hint warn">{t("camw.badPoints")}</p> })}
        <p class="cw-hint">{t("camw.s3Hint")}</p>
    }
    .into_any()
}

/// Weiter-Knopf: (Text, gesperrt)
fn next_state() -> (String, bool) {
    st(|s| {
        let has = s.frame.is_some();
        match s.step {
            1 => (format!("{} →", t("camw.next")), !has),
            2 => (
                format!("{} →", t("camw.check")),
                !has || next_index(&s.clicks) >= 0,
            ),
            _ => (format!("✔ {}", t("camw.save")), current_h(s).is_none()),
        }
    })
    .unwrap_or_default()
}

// ---------------------------------------------------------------------
// Öffnen
// ---------------------------------------------------------------------

/// Assistent öffnen (Knopf 🎯 im Kamera-Fenster, Bild auf der Arbeitsfläche ohne Ausrichtung, camera.ts openAlign)
pub(crate) fn open() {
    GEN.with(|g| g.set(g.get() + 1));
    let calib = camtech::get("calib");
    let ck1 = field(&calib, "k1");
    let k1 = jnum(&if ck1.is_null() || ck1.is_undefined() {
        camtech::get("k1")
    } else {
        ck1
    });
    let bed = camtech::bed_size();
    let lp = cm::mark_positions(bed.0, bed.1, 0.15);
    let laser_pts = [lp[0], lp[1], lp[2], lp[3]];
    let mut manual_pts = [[0.0, 0.0], [bed.0, 0.0], [bed.0, bed.1], [0.0, bed.1]];
    let m = camtech::host_call("machine", &[]).unwrap_or(JsValue::UNDEFINED);
    let mut laser = field(&m, "mode").as_string().as_deref() == Some("laser");
    // gemerkte Werte der Kreuze ({...Vorgabe, ...gemerkt})
    let mut mark = ["8".to_string(), "1500".into(), "10".into()];
    let stored = camtech::window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|ls| ls.get_item(KEY_MARK).ok().flatten())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "{}".into());
    if let Ok(o) = js_sys::JSON::parse(&stored) {
        if o.is_object() {
            for (i, k) in ["power", "speed", "size"].iter().enumerate() {
                if Reflect::has(&o, &(*k).into()).unwrap_or(false) {
                    mark[i] = js_str(&field(&o, k));
                }
            }
        }
    }
    // bei vorhandener Ausrichtung: Punkte und Methode übernehmen
    let mut clicks = [None; 4];
    let cp = field(&calib, "pts");
    if calib.is_truthy() && js_sys::Array::is_array(&cp) {
        let a: js_sys::Array = cp.unchecked_into();
        if a.length() == 4 {
            let p: Vec<JsValue> = a.iter().collect();
            let num = |o: &JsValue, k: &str| jnum(&field(o, k));
            let same = p.iter().enumerate().all(|(i, o)| {
                field(o, "x").as_f64() == Some(laser_pts[i][0])
                    && field(o, "y").as_f64() == Some(laser_pts[i][1])
            });
            if !same {
                laser = false;
                for (i, o) in p.iter().enumerate() {
                    manual_pts[i] = [num(o, "x"), num(o, "y")];
                }
            }
            for (i, o) in p.iter().enumerate() {
                clicks[i] = Some([num(o, "nx"), num(o, "ny")]);
            }
        }
    }
    ST.with(|s| {
        *s.borrow_mut() = Some(St {
            frame: None,
            step: 1,
            k1,
            grid: true,
            laser,
            mark,
            laser_pts,
            manual_pts,
            clicks,
            dragging: -1,
            bed,
            rot180: camtech::get("rot180").is_truthy(),
            mirror: camtech::get("mirror").is_truthy(),
        })
    });
    let res = dlg::open_slot(SLOT, move || {
        let u = Ui {
            rev: RwSignal::new(0),
            k1: RwSignal::new(k1),
            empty: RwSignal::new((true, String::new())),
            canvas: NodeRef::new(),
            loupe: NodeRef::new(),
        };
        UI.with(|x| *x.borrow_mut() = Some(u));
        let step_is = move |n: u8| {
            u.rev.get();
            st(|s| s.step == n).unwrap_or(false)
        };
        view! {
            <div id="cam-wiz" class="dlg-overlay cam-wiz"
                on:keydown=move |ev: leptos::ev::KeyboardEvent| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }>
                <div class="cam-wiz-box" role="dialog">
                    <div class="cam-wiz-view">
                        <canvas id="cw-canvas" node_ref=u.canvas
                            on:pointerdown=move |ev: leptos::ev::PointerEvent| pointer_down(ev)
                            on:pointermove=move |ev: leptos::ev::PointerEvent| pointer_move(ev)
                            on:pointerup=move |_| pointer_up()
                            on:pointerleave=move |_| hide_loupe()></canvas>
                        <canvas id="cw-loupe" class="cw-loupe" node_ref=u.loupe></canvas>
                        <div class="cw-empty" id="cw-empty" style:display=move || if u.empty.with(|e| e.0) { "" } else { "none" }>
                            {move || u.empty.with(|e| e.1.clone())}</div>
                    </div>
                    <div class="cam-wiz-side">
                        <h3>"🎯 "{t("camw.title")}</h3>
                        <div class="cw-steps">
                            <span data-s="1" class:on=move || step_is(1)>"1 · "{t("camw.s1")}</span>
                            <span data-s="2" class:on=move || step_is(2)>"2 · "{t("camw.s2")}</span>
                            <span data-s="3" class:on=move || step_is(3)>"3 · "{t("camw.s3")}</span>
                        </div>
                        <div id="cw-body" class="cw-body">{move || { u.rev.get(); body() }}</div>
                        <div class="dlg-buttons">
                            <button id="cw-cancel" class="btn-secondary" on:click=move |_| close()>{t("dlg.cancel")}</button>
                            <button id="cw-back" class="btn-secondary" style:display=move || if step_is(1) { "none" } else { "" }
                                on:click=move |_| back()>"← "{t("camw.back")}</button>
                            <button id="cw-next" class="btn-primary" style="flex:1;"
                                disabled=move || { u.rev.get(); next_state().1 }
                                on:click=move |_| next()>{move || { u.rev.get(); next_state().0 }}</button>
                        </div>
                    </div>
                </div>
            </div>
        }
    });
    if res.is_err() {
        ST.with(|s| *s.borrow_mut() = None);
        UI.with(|u| *u.borrow_mut() = None);
        return;
    }
    if RESIZE.with(|r| r.borrow().is_none()) {
        let cb = Closure::<dyn FnMut()>::new(draw);
        let _ = camtech::window()
            .add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        RESIZE.with(|r| *r.borrow_mut() = Some(cb));
    }
    spawn_local(grab());
}

/// Assistent öffnen (aus camera.ts, wenn die Kamera aus Rust läuft)
#[wasm_bindgen]
pub fn camera_align() {
    open();
}
