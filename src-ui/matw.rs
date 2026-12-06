//! MATERIAL ERKENNEN ALS RUST-FENSTER (Schalter „Rust“) – dasselbe Fenster wie src/camera/materialDialog.ts (Kennungen,
//! Klassen, Texte), dort bleibt die alte Fassung als Ersatz.
//!
//! Ablauf: 1. Kamera ausrichten  2. leeres Bett aufnehmen  3. Material auflegen, erkennen  4. Ecken prüfen/ziehen
//!         5. übernehmen → Material-Platte (alles ohne Material wird „verbraucht“).
//!
//! Rust holt das Standbild (camtech.rs), entzerrt es aufs Bett (camwarp.rs), merkt sich das Bild vom leeren Bett (klein,
//! als JPEG im Speicher des Fensters – gilt nur für dieselbe Ausrichtung und Bettgröße), erkennt das Material
//! (materialdetect.rs – dieselbe Rechnung wie bisher), malt Bild, Masken und Ecken und rechnet Ziehen, Maße und Winkel.
//! Die Platte selbst setzt weiter das Programm (host.plate → applyPlateFromCamera in stock.ts); Rust sagt ihm je Zelle,
//! ob sie verbraucht ist.
use crate::camalign::{ctx2d, warper};
use crate::camtech::{self, field, jnum, js_str, t, tv};
use crate::camwarp::WarpOptions;
use crate::dlg;
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::materialdetect as md;
use js_sys::Reflect;
use leptos::html::{Canvas, Input};
use leptos::prelude::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::f64::consts::PI;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlCanvasElement;

const SLOT: &str = "matdlg";
const REF_KEY: &str = "cnc_craft_camera_ref";
/// Pixel der langen Bettseite für die Erkennung
const LONG: f64 = 600.0;

type P = [f64; 2];

/// Bild vom Bett (RGBA, Zeile 0 oben)
struct Img {
    w: usize,
    h: usize,
    data: Vec<u8>,
}
struct RefStore {
    img: Img,
    bed_w: f64,
    bed_h: f64,
    calib_date: JsValue,
    date: String,
}
/// Ergebnis der Erkennung (wie DetectResult)
struct Res {
    w: usize,
    h: usize,
    plate: Vec<u8>,
    holes: Vec<u8>,
    coverage: f64,
    hole_count: f64,
    used_ref: bool,
}
struct St {
    bed: (f64, f64),
    shot: Option<(Img, HtmlCanvasElement)>,
    res: Option<Res>,
    /// Ecken der Platte in mm
    corners: Vec<P>,
    drag: i32,
}

#[derive(Clone, Copy)]
struct Ui {
    s1: RwSignal<(String, String)>,
    ref_ok: RwSignal<String>,
    info: RwSignal<String>,
    apply_off: RwSignal<bool>,
    empty: RwSignal<bool>,
    canvas: NodeRef<Canvas>,
    sens: NodeRef<Input>,
    min_hole: NodeRef<Input>,
    use_holes: NodeRef<Input>,
}

thread_local! {
    static ST: RefCell<Option<St>> = const { RefCell::new(None) };
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
    /// Bild vom leeren Bett (bleibt für das nächste Öffnen, wie im bisherigen Fenster)
    static REF: RefCell<Option<RefStore>> = const { RefCell::new(None) };
    static REF_LOADING: RefCell<Option<(web_sys::HtmlImageElement, Closure<dyn FnMut()>)>> = const { RefCell::new(None) };
}

fn st<R>(f: impl FnOnce(&mut St) -> R) -> Option<R> {
    ST.with(|s| s.borrow_mut().as_mut().map(f))
}
fn ui() -> Option<Ui> {
    UI.with(|u| *u.borrow())
}

// ---------------------------------------------------------------------
// Rechnung (ohne Fenster)
// ---------------------------------------------------------------------

/// Größe des Erkennungsbilds (lange Seite 600, kurze mindestens 32)
fn size(bw: f64, bh: f64) -> (f64, f64) {
    if bw >= bh {
        (LONG, 32f64.max(js_round(LONG * bh / bw)))
    } else {
        (32f64.max(js_round(LONG * bw / bh)), LONG)
    }
}
/// Punkt im Viereck (beliebige Ecken-Reihenfolge, nicht überkreuzt) – wie inQuad in materialDetect.ts
fn in_quad(x: f64, y: f64, q: &[P]) -> bool {
    let mut inside = false;
    let n = q.len();
    if n == 0 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        if ((q[i][1] > y) != (q[j][1] > y))
            && x < ((q[j][0] - q[i][0]) * (y - q[i][1])) / (q[j][1] - q[i][1]) + q[i][0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}
/// Lauflängen (abwechselnd 0 und 1, beginnt mit 0) wieder zur Maske; None = passt nicht
fn runs_to_mask(v: &Value, n: usize) -> Option<Vec<u8>> {
    let mut m = vec![0u8; n];
    let (mut at, mut on) = (0usize, false);
    for r in v.as_array()? {
        let r = r.as_u64()? as usize;
        if at + r > n {
            return None;
        }
        if on {
            m[at..at + r].fill(1);
        }
        at += r;
        on = !on;
    }
    (at == n).then_some(m)
}
/// Antwort von materialdetect.rs als Ergebnis und Ecken
fn from_summary(x: &Value) -> Option<(Res, Vec<P>)> {
    let w = x.get("w")?.as_u64()? as usize;
    let h = x.get("h")?.as_u64()? as usize;
    let plate = runs_to_mask(x.get("plate")?, w * h)?;
    let holes = runs_to_mask(x.get("holes")?, w * h)?;
    let num = |k: &str| x.get(k).and_then(|v| v.as_f64()).filter(|v| v.is_finite());
    let (coverage, hole_count, _) = (num("coverage")?, num("holeCount")?, num("threshold")?);
    let corners = x
        .get("corners")?
        .as_array()?
        .iter()
        .map(|p| {
            [
                p.get("x").and_then(|v| v.as_f64()).unwrap_or(f64::NAN),
                p.get("y").and_then(|v| v.as_f64()).unwrap_or(f64::NAN),
            ]
        })
        .collect();
    let used_ref = x.get("usedRef").and_then(|v| v.as_bool()).unwrap_or(false);
    Some((
        Res {
            w,
            h,
            plate,
            holes,
            coverage,
            hole_count,
            used_ref,
        },
        corners,
    ))
}
/// Schräglage als kleiner Winkel (−45…45°) – welche Kante „unten“ ist, spielt keine Rolle
fn small_angle(a: P, b: P) -> f64 {
    let raw = (b[1] - a[1]).atan2(b[0] - a[0]) * 180.0 / PI;
    ((raw % 90.0) + 135.0) % 90.0 - 45.0
}

// ---------------------------------------------------------------------
// Bild
// ---------------------------------------------------------------------

/// parseFloat(#id) || 300 (wie bed() im Fenster)
fn bed() -> (f64, f64) {
    camtech::bed_size()
}
fn calib() -> JsValue {
    camtech::get("calib")
}

/// Aktuelles Kamerabild entzerrt als Bett von oben; None = keine Kamera / nicht ausgerichtet
async fn snapshot() -> Option<(Img, HtmlCanvasElement)> {
    let c = calib();
    if !c.is_truthy() {
        return None;
    }
    let f = camtech::grab_still().await?;
    let (bw, bh) = bed();
    let (sw, sh) = size(bw, bh);
    let hv = field(&c, "H");
    let h = if hv.is_truthy() {
        let mut m = [0.0; 9];
        for (i, x) in m.iter_mut().enumerate() {
            *x = jnum(&Reflect::get(&hv, &(i as u32).into()).unwrap_or(JsValue::UNDEFINED));
        }
        Some(m)
    } else {
        None
    };
    let o = WarpOptions {
        bed: true,
        k1: jnum(&field(&c, "k1")),
        rot180: camtech::get("rot180").is_truthy(),
        mirror: camtech::get("mirror").is_truthy(),
        h,
        bed_w: bw,
        bed_h: bh,
        out_w: sw as u32,
        out_h: sh as u32,
    };
    let wp = warper()?;
    if !wp.render(&f.src, f.w, f.h, &o) {
        return None;
    }
    let cv: HtmlCanvasElement = camtech::document()
        .create_element("canvas")
        .ok()?
        .dyn_into()
        .ok()?;
    cv.set_width(sw as u32);
    cv.set_height(sh as u32);
    let opts = js_sys::Object::new();
    let _ = Reflect::set(&opts, &"willReadFrequently".into(), &true.into());
    let ctx: web_sys::CanvasRenderingContext2d = cv
        .get_context_with_context_options("2d", &opts)
        .ok()??
        .dyn_into()
        .ok()?;
    ctx.draw_image_with_html_canvas_element(&wp.canvas, 0.0, 0.0)
        .ok()?;
    let d = ctx.get_image_data(0.0, 0.0, sw, sh).ok()?;
    Some((
        Img {
            w: sw as usize,
            h: sh as usize,
            data: d.data().0,
        },
        cv,
    ))
}

/// gemerktes Bild vom leeren Bett laden (einmal; kommt später an, dann Anzeige neu)
fn load_ref() {
    if REF.with(|r| r.borrow().is_some()) || REF_LOADING.with(|r| r.borrow().is_some()) {
        return;
    }
    let Some(raw) = camtech::window()
        .local_storage()
        .ok()
        .flatten()
        .and_then(|ls| ls.get_item(REF_KEY).ok().flatten())
    else {
        return;
    };
    let Ok(raw) = js_sys::JSON::parse(&raw) else {
        return;
    };
    let jpg = field(&raw, "jpg");
    if !jpg.is_truthy() {
        return;
    }
    let Ok(im) = web_sys::HtmlImageElement::new() else {
        return;
    };
    let im2 = im.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        REF_LOADING.with(|r| r.borrow_mut().take());
        let (w, h) = (jnum(&field(&raw, "w")), jnum(&field(&raw, "h")));
        let got = (|| {
            let cv: HtmlCanvasElement = camtech::document()
                .create_element("canvas")
                .ok()?
                .dyn_into()
                .ok()?;
            cv.set_width(w as u32);
            cv.set_height(h as u32);
            let opts = js_sys::Object::new();
            let _ = Reflect::set(&opts, &"willReadFrequently".into(), &true.into());
            let ctx: web_sys::CanvasRenderingContext2d = cv
                .get_context_with_context_options("2d", &opts)
                .ok()??
                .dyn_into()
                .ok()?;
            ctx.draw_image_with_html_image_element(&im2, 0.0, 0.0)
                .ok()?;
            let d = ctx.get_image_data(0.0, 0.0, w, h).ok()?;
            Some(Img {
                w: w as usize,
                h: h as usize,
                data: d.data().0,
            })
        })();
        let Some(img) = got else { return };
        REF.with(|r| {
            *r.borrow_mut() = Some(RefStore {
                img,
                bed_w: jnum(&field(&raw, "bedW")),
                bed_h: jnum(&field(&raw, "bedH")),
                calib_date: field(&raw, "calibDate"),
                date: js_str(&field(&raw, "date")),
            })
        });
        status();
    });
    im.set_onload(Some(cb.as_ref().unchecked_ref()));
    im.set_src(&js_str(&jpg));
    REF_LOADING.with(|r| *r.borrow_mut() = Some((im, cb)));
}

/// gilt das Leerbild noch? (dieselbe Bettgröße und Ausrichtung)
fn ref_valid() -> bool {
    let c = calib();
    let (bw, bh) = bed();
    c.is_truthy()
        && REF.with(|r| {
            r.borrow().as_ref().is_some_and(|r| {
                r.bed_w == bw && r.bed_h == bh && r.calib_date == field(&c, "date")
            })
        })
}

// ---------------------------------------------------------------------
// Anzeige
// ---------------------------------------------------------------------

fn status() {
    let Some(u) = ui() else { return };
    let on = calib().is_truthy();
    u.s1.set(if on {
        ("✔".into(), "mat-ok".into())
    } else {
        (format!("✖ {}", t("mat.noCalib")), "mat-bad".into())
    });
    let txt = if ref_valid() {
        let d = REF.with(|r| {
            r.borrow()
                .as_ref()
                .map(|r| r.date.clone())
                .unwrap_or_default()
        });
        let d = js_sys::Date::new(&d.into());
        let s = Reflect::get(&d, &"toLocaleString".into())
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .and_then(|f| f.call0(&d).ok())
            .map(|s| js_str(&s))
            .unwrap_or_default();
        format!("✔ {s}")
    } else if REF.with(|r| r.borrow().is_some()) {
        t("mat.refOld")
    } else {
        String::new()
    };
    u.ref_ok.set(txt);
}

fn use_holes() -> bool {
    ui().and_then(|u| u.use_holes.get_untracked())
        .is_some_and(|e| e.checked())
}

fn draw() {
    let Some(u) = ui() else { return };
    let Some(cv) = u.canvas.get_untracked() else {
        return;
    };
    let cv: HtmlCanvasElement = cv;
    let Some(g) = ctx2d(&cv) else { return };
    let (w, h) = (cv.width() as f64, cv.height() as f64);
    g.clear_rect(0.0, 0.0, w, h);
    let holes_on = use_holes();
    st(|s| {
        u.empty.set(s.shot.is_none());
        let Some((_, shot)) = &s.shot else { return };
        let _ = g.draw_image_with_html_canvas_element_and_dw_and_dh(shot, 0.0, 0.0, w, h);
        if let Some(r) = &s.res {
            // grün = Material, rot = Löcher (halb durchsichtig)
            let mut px = vec![0u8; r.w * r.h * 4];
            for i in 0..r.w * r.h {
                let c: Option<[u8; 4]> = if r.holes[i] != 0 && holes_on {
                    Some([255, 70, 60, 110])
                } else if r.plate[i] != 0 {
                    Some([60, 220, 120, 70])
                } else {
                    None
                };
                if let Some(c) = c {
                    px[i * 4..i * 4 + 4].copy_from_slice(&c);
                }
            }
            let ov: Option<HtmlCanvasElement> = camtech::document()
                .create_element("canvas")
                .ok()
                .and_then(|e| e.dyn_into().ok());
            if let Some(ov) = ov {
                ov.set_width(r.w as u32);
                ov.set_height(r.h as u32);
                let id = web_sys::ImageData::new_with_u8_clamped_array_and_sh(
                    wasm_bindgen::Clamped(&px),
                    r.w as u32,
                    r.h as u32,
                );
                if let (Some(o), Ok(id)) = (ctx2d(&ov), id) {
                    let _ = o.put_image_data(&id, 0.0, 0.0);
                    let _ =
                        g.draw_image_with_html_canvas_element_and_dw_and_dh(&ov, 0.0, 0.0, w, h);
                }
            }
        }
        if s.corners.len() == 4 {
            let (bw, bh) = s.bed;
            let to_cv = |p: &P| (p[0] / bw * w, (1.0 - p[1] / bh) * h);
            g.set_stroke_style_str("#ffd23f");
            g.set_line_width(2.0);
            g.begin_path();
            for (i, p) in s.corners.iter().enumerate() {
                let (x, y) = to_cv(p);
                if i > 0 {
                    g.line_to(x, y);
                } else {
                    g.move_to(x, y);
                }
            }
            g.close_path();
            g.stroke();
            g.set_fill_style_str("#ffd23f");
            for p in &s.corners {
                let (x, y) = to_cv(p);
                g.begin_path();
                let _ = g.arc(x, y, 6.0, 0.0, PI * 2.0);
                g.fill();
            }
        }
    });
}

fn info() {
    let Some(u) = ui() else { return };
    let holes_on = use_holes();
    let Some(out) = st(|s| {
        let r = s.res.as_ref()?;
        let ok = s.corners.len() == 4;
        let side = |a: P, c: P| (a[0] - c[0]).hypot(a[1] - c[1]);
        let (w, h, ang) = if ok {
            (
                side(s.corners[0], s.corners[1]),
                side(s.corners[1], s.corners[2]),
                small_angle(s.corners[0], s.corners[1]),
            )
        } else {
            (0.0, 0.0, small_angle([0.0, 0.0], [0.0, 0.0]))
        };
        let text = if r.coverage < 0.02 {
            t("mat.nothing")
        } else {
            let n = if holes_on { r.hole_count } else { 0.0 };
            let mut s = tv(
                "mat.result",
                &[
                    ("w", to_fixed(w, 0)),
                    ("h", to_fixed(h, 0)),
                    ("a", to_fixed(ang, 1)),
                    ("n", js_num(n)),
                ],
            );
            if !r.used_ref {
                s = format!("{s} {}", t("mat.noRefWarn"));
            }
            s
        };
        Some((text, r.coverage < 0.02 || !ok))
    })
    .flatten() else {
        u.info.set(String::new());
        u.apply_off.set(true);
        return;
    };
    u.info.set(out.0);
    u.apply_off.set(out.1);
}

fn no_cam() {
    camtech::log(&t("mat.noCam"));
    if let Some(u) = ui() {
        u.info.set(t("mat.noCam"));
    }
}

// ---------------------------------------------------------------------
// Bedienung
// ---------------------------------------------------------------------

async fn detect() {
    if !calib().is_truthy() {
        camtech::log(&t("mat.noCalib"));
        status();
        return;
    }
    let shot = snapshot().await;
    let Some(u) = ui() else { return };
    let Some(shot) = shot else {
        st(|s| s.shot = None);
        no_cam();
        return;
    };
    let Some(bw) = st(|s| s.bed.0) else { return };
    let bh = st(|s| s.bed.1).unwrap_or(300.0);
    let mm_per_px = bw / size(bw, bh).0;
    let mh = u
        .min_hole
        .get_untracked()
        .map(|e| js_sys::parse_float(&e.value()))
        .unwrap_or(f64::NAN);
    let min_hole = if mh.is_nan() || mh == 0.0 { 0.0 } else { mh }.max(0.0);
    let sens = u
        .sens
        .get_untracked()
        .map(|e| jnum(&e.value().into()))
        .unwrap_or(0.0);
    let valid = ref_valid();
    let (img, cv) = shot;
    let (w, h) = (img.w, img.h);
    // wie bisher: Rust rechnet (materialdetect.rs) – erst das Bild mit Material, dann das leere Bett
    let got = REF.with(|r| {
        let rf = r.borrow();
        let reference = if valid {
            rf.as_ref().map(|r| &r.img)
        } else {
            None
        };
        if w * h == 0 || reference.is_some_and(|r| r.w != w || r.h != h) {
            return Value::Null;
        }
        let job: Result<md::Job, _> = serde_json::from_value(json!({
            "w": w, "h": h, "hasRef": reference.is_some(), "mmPerPx": mm_per_px,
            "sensitivity": sens, "minHoleMm2": min_hole,
        }));
        match job {
            Ok(job) => md::detect(&img.data, reference.map(|r| &r.data[..]), &job),
            Err(_) => Value::Null,
        }
    });
    let parsed = from_summary(&got);
    st(|s| {
        s.shot = Some((img, cv));
        match parsed {
            Some((r, c)) => {
                s.corners = if c.len() == 4 { c } else { Vec::new() };
                s.res = Some(r);
            }
            None => {
                s.res = None;
                s.corners = Vec::new();
            }
        }
    });
    draw();
    info();
}

async fn take_ref() {
    let c = calib();
    if !c.is_truthy() {
        camtech::log(&t("mat.noCalib"));
        status();
        return;
    }
    let Some((img, cv)) = snapshot().await else {
        no_cam();
        return;
    };
    let Some((bw, bh)) = st(|s| s.bed) else {
        return;
    };
    let date = js_sys::Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    let calib_date = field(&calib(), "date");
    if let Ok(Some(ls)) = camtech::window().local_storage() {
        if let Ok(jpg) = cv.to_data_url_with_type_and_encoder_options("image/jpeg", &0.85.into()) {
            let o = js_sys::Object::new();
            let set = |k: &str, v: JsValue| {
                let _ = Reflect::set(&o, &k.into(), &v);
            };
            set("jpg", jpg.into());
            set("w", (img.w as f64).into());
            set("h", (img.h as f64).into());
            set("bedW", bw.into());
            set("bedH", bh.into());
            set("calibDate", calib_date.clone());
            set("date", date.clone().into());
            if let Ok(s) = js_sys::JSON::stringify(&o) {
                let _ = ls.set_item(REF_KEY, &js_str(&s.into())); // zu groß: gilt bis zum Neustart
            }
        }
    }
    let copy = Img {
        w: img.w,
        h: img.h,
        data: img.data.clone(),
    };
    REF.with(|r| {
        *r.borrow_mut() = Some(RefStore {
            img: copy,
            bed_w: bw,
            bed_h: bh,
            calib_date,
            date,
        })
    });
    st(|s| {
        s.shot = Some((img, cv));
        s.res = None;
        s.corners = Vec::new();
    });
    draw();
    info();
    status();
    camtech::log(&t("mat.refSaved"));
}

/// Zeiger → Bildpunkt der Vorschau
fn pos(cv: &HtmlCanvasElement, ev: &web_sys::PointerEvent) -> (f64, f64) {
    let r = cv.get_bounding_client_rect();
    let g = |k: &str| {
        Reflect::get(ev, &k.into())
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
    };
    (
        (g("clientX") - r.left()) * cv.width() as f64 / r.width(),
        (g("clientY") - r.top()) * cv.height() as f64 / r.height(),
    )
}
fn near(s: &St, cv: &HtmlCanvasElement, p: (f64, f64)) -> i32 {
    let (bw, bh) = s.bed;
    let (w, h) = (cv.width() as f64, cv.height() as f64);
    s.corners
        .iter()
        .position(|c| {
            let q = (c[0] / bw * w, (1.0 - c[1] / bh) * h);
            (q.0 - p.0).hypot(q.1 - p.1) < 12.0
        })
        .map_or(-1, |i| i as i32)
}

fn apply() {
    let Some(Some((corners, (bw, bh)))) =
        st(|s| (s.res.is_some() && s.corners.len() == 4).then(|| (s.corners.clone(), s.bed)))
    else {
        return;
    };
    let used = camtech::host_call("usedArea", &[])
        .map(|v| v.is_truthy())
        .unwrap_or(false);
    if used
        && !camtech::window()
            .confirm_with_message(&t("mat.confirmReplace"))
            .unwrap_or(false)
    {
        return;
    }
    let holes_on = use_holes();
    // je Zelle (Mitte in mm): verbraucht, wenn außerhalb der Platte oder (Löcher an) in einem Loch
    let Some(Some((rw, rh, holes))) = st(|s| s.res.as_ref().map(|r| (r.w, r.h, r.holes.clone())))
    else {
        return;
    };
    let k = rw as f64 / bw; // Pixel pro mm
    let is_used = Closure::<dyn FnMut(f64, f64) -> bool>::new(move |x: f64, y: f64| {
        if !in_quad(x, y, &corners) {
            return true;
        }
        if !holes_on {
            return false;
        }
        let c = (x * k).floor();
        let row = rh as f64 - 1.0 - (y * k).floor();
        c >= 0.0
            && row >= 0.0
            && c < rw as f64
            && row < rh as f64
            && holes[row as usize * rw + c as usize] != 0
    });
    let p = camtech::host_call(
        "plate",
        &[
            bw.into(),
            bh.into(),
            is_used.as_ref().clone(),
            t("mat.label").into(),
        ],
    );
    drop(is_used);
    let Ok(p) = p else { return };
    camtech::log(&tv("mat.applied", &[("p", to_fixed(jnum(&p), 1))]));
    close();
}

fn close() {
    ST.with(|s| *s.borrow_mut() = None);
    UI.with(|u| *u.borrow_mut() = None);
    dlg::close_slot(SLOT);
}

// ---------------------------------------------------------------------
// Öffnen
// ---------------------------------------------------------------------

pub(crate) fn open() {
    load_ref();
    let b = bed();
    ST.with(|s| {
        *s.borrow_mut() = Some(St {
            bed: b,
            shot: None,
            res: None,
            corners: Vec::new(),
            drag: -1,
        })
    });
    // Vorschau im Seitenverhältnis des Betts
    let ch = js_round(560.0 * b.1 / b.0);
    let res = dlg::open_slot(SLOT, move || {
        let u = Ui {
            s1: RwSignal::new((String::new(), String::new())),
            ref_ok: RwSignal::new(String::new()),
            info: RwSignal::new(String::new()),
            apply_off: RwSignal::new(true),
            empty: RwSignal::new(true),
            canvas: NodeRef::new(),
            sens: NodeRef::new(),
            min_hole: NodeRef::new(),
            use_holes: NodeRef::new(),
        };
        UI.with(|x| *x.borrow_mut() = Some(u));
        let on_down = move |ev: leptos::ev::PointerEvent| {
            let Some(cv) = u.canvas.get_untracked() else {
                return;
            };
            let p = pos(&cv, &ev);
            let d = st(|s| {
                s.drag = near(s, &cv, p);
                s.drag
            });
            if d.is_some_and(|d| d >= 0) {
                let _ = cv.set_pointer_capture(ev.pointer_id());
            }
        };
        let on_move = move |ev: leptos::ev::PointerEvent| {
            let Some(cv) = u.canvas.get_untracked() else {
                return;
            };
            let p = pos(&cv, &ev);
            let (w, h) = (cv.width() as f64, cv.height() as f64);
            let r = st(|s| {
                if s.drag >= 0 {
                    let (bw, bh) = s.bed;
                    let (x, y) = (p.0.min(w).max(0.0), p.1.min(h).max(0.0));
                    s.corners[s.drag as usize] = [(x / w) * bw, (1.0 - y / h) * bh];
                    None
                } else {
                    Some(near(s, &cv, p) >= 0)
                }
            });
            match r {
                Some(None) => {
                    draw();
                    info();
                }
                Some(Some(hit)) => {
                    let _ = cv
                        .unchecked_ref::<web_sys::HtmlElement>()
                        .style()
                        .set_property("cursor", if hit { "grab" } else { "default" });
                }
                None => {}
            }
        };
        view! {
            <div id="mat-dialog-overlay" class="dlg-overlay"
                on:keydown=move |ev: leptos::ev::KeyboardEvent| { ev.stop_propagation(); if ev.key() == "Escape" { close(); } }>
                <div class="dlg-box" role="dialog" style="width:600px;max-width:calc(100vw - 32px);max-height:calc(100vh - 40px);overflow:auto;">
                    <h3>"🧱 "{t("mat.title")}</h3>
                    // eigener Text des Programms (darf <b> enthalten, eigene Sprachpakete laufen durch safeText)
                    <div class="mat-beta" inner_html=format!("⚠️ {}", t("mat.beta"))></div>
                    <ol class="mat-steps">
                        <li>{t("mat.s1")}" "<span id="mat-s1-ok" class=move || u.s1.with(|s| s.1.clone())>{move || u.s1.with(|s| s.0.clone())}</span></li>
                        <li>{t("mat.s2")}" "<button id="mat-ref" class="btn-secondary btn-compact" on:click=move |_| spawn_local(take_ref())>
                            "📷 "{t("mat.refBtn")}</button>" "<span id="mat-ref-ok" class="mat-ok">{move || u.ref_ok.get()}</span></li>
                        <li>{t("mat.s3")}" "<button id="mat-detect" class="btn-primary btn-compact" on:click=move |_| spawn_local(detect())>
                            "🔍 "{t("mat.detectBtn")}</button></li>
                        <li>{t("mat.s4")}</li>
                        <li>{t("mat.s5")}</li>
                    </ol>
                    <div class="mat-view">
                        <canvas id="mat-canvas" width="560" height=js_num(ch) node_ref=u.canvas
                            on:pointerdown=on_down on:pointermove=on_move on:pointerup=move |_| { st(|s| s.drag = -1); }></canvas>
                        <div id="mat-empty" class="mat-empty" style:display=move || if u.empty.get() { "" } else { "none" }>{t("mat.empty")}</div>
                    </div>
                    <div class="mat-row">
                        <label>{t("mat.sens")}" "<input id="mat-sens" type="range" min="-50" max="50" step="5" value="0" node_ref=u.sens
                            on:change=move |_| { if st(|s| s.shot.is_some()) == Some(true) { spawn_local(detect()); } }/></label>
                        <label>{t("mat.minHole")}" "<input id="mat-minhole" type="number" min="0" step="10" value="30" style="width:70px;" node_ref=u.min_hole
                            on:change=move |_| { if st(|s| s.shot.is_some()) == Some(true) { spawn_local(detect()); } }/></label>
                        <label><input id="mat-useholes" type="checkbox" checked node_ref=u.use_holes on:change=move |_| { draw(); info(); }/>" "{t("mat.useHoles")}</label>
                    </div>
                    <div id="mat-info" class="dlg-hint">{move || u.info.get()}</div>
                    <details class="mat-tips"><summary>{t("mat.tipsTitle")}</summary><ul>
                        <li>{t("mat.tip1")}</li><li>{t("mat.tip2")}</li><li>{t("mat.tip3")}</li><li>{t("mat.tip4")}</li><li>{t("mat.tip5")}</li>
                    </ul></details>
                    <div class="dlg-buttons">
                        <button id="mat-cancel" class="btn-secondary" on:click=move |_| close()>{t("dlg.cancel")}</button>
                        <button id="mat-apply" class="btn-primary" disabled=move || u.apply_off.get() on:click=move |_| apply()>"✔ "{t("mat.apply")}</button>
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
    status();
}

/// Fenster öffnen (aus camera.ts, wenn die Kamera aus Rust läuft)
#[wasm_bindgen]
pub fn camera_material() {
    open();
}
