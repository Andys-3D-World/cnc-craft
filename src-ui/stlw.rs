//! 3D-IMPORT-FENSTER (STL, 3MF, OBJ, STEP) ALS RUST-FENSTER – vorher showStlDialog in src/stlInteraction.ts und
//! Mesh3DPreview / render2D in src/stlPreview.ts: Ansicht wählen, Schnitthöhe wählen, Vorschau (schattiertes Modell mit
//! roter Schnittebene, 2D-Konturen mit Maßen), „Automatisch zerlegen“. Gerechnet wird hier mit denselben Rust-Teilen wie
//! bisher (stlslice.rs, stlshade.rs) – das Netz liegt dafür einmal in diesem Fenster. Die roten Linien und das 2D-Bild
//! malt wie bisher der gemeinsame Rust-Maler für kleine Bilder (host.smallBegin / smallStart), sonst das Fenster selbst.
//! Was beim Einfügen passiert (Formen bauen, in der App nochmal in Rust nachrechnen) bleibt beim Aufrufer (host.insert).
//! Farben: Blau = Außenkontur, Gelb = Loch, Rot = offene Linie (Modell undicht). Der Dateiname steht nur maskiert da.
use crate::fixw::{arr, get, Host};
use crate::jsmath::{cos, sin};
use crate::stlshade::{self, Fit};
use crate::stlslice::{self, Slab, View, Welded};
use js_sys::{Function, Object, Reflect};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, Element, HtmlCanvasElement, HtmlElement, HtmlInputElement};

const VIEWS: [&str; 6] = ["top", "front", "left", "bottom", "back", "right"];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn jstr(v: &JsValue) -> String {
    v.as_string().unwrap_or_else(|| {
        Reflect::get(&js_sys::global(), &"String".into())
            .ok()
            .and_then(|f| f.dyn_into::<Function>().ok())
            .and_then(|f| f.call1(&JsValue::NULL, v).ok())
            .and_then(|s| s.as_string())
            .unwrap_or_default()
    })
}
/// `x.toFixed(d)` wie in JavaScript
fn fixed(x: f64, d: u8) -> String {
    js_sys::Number::from(x).to_fixed(d).map(String::from).unwrap_or_default()
}
/// `parseFloat(s) || d`
fn pf_or(s: &str, d: f64) -> f64 {
    let x = js_sys::parse_float(s);
    if x.is_nan() || x == 0.0 {
        d
    } else {
        x
    }
}

/// ein Zeichen-Gegenüber: echtes 2D-Bild oder die Aufnahme des Rust-Malers (gleiche Befehle)
struct Cx(JsValue);
impl Cx {
    fn call(&self, m: &str, args: &[JsValue]) {
        if let Ok(f) = Reflect::get(&self.0, &m.into()).and_then(|f| f.dyn_into::<Function>()) {
            let _ = f.apply(&self.0, &args.iter().collect::<js_sys::Array>());
        }
    }
    fn set(&self, k: &str, v: JsValue) {
        let _ = Reflect::set(&self.0, &k.into(), &v);
    }
}

/// was im 2D-Bild und auf dem 3D-Bild gezeichnet wird
struct Loops {
    height: f64,
    loops: Vec<(Vec<(f64, f64)>, bool, bool)>,
    min_u: f64,
    max_u: f64,
    min_v: f64,
    max_v: f64,
}
fn loops_of(s: &stlslice::Slice, holes: bool) -> Loops {
    Loops {
        height: s.height,
        loops: s
            .loops
            .iter()
            .filter(|l| holes || !l.is_hole)
            .map(|l| (l.points.iter().map(|p| (p.u, p.v)).collect(), l.closed, l.is_hole))
            .collect(),
        min_u: s.min_u,
        max_u: s.max_u,
        min_v: s.min_v,
        max_v: s.max_v,
    }
}
fn num_or(v: &Value, k: &str, d: f64) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(d)
}

struct St {
    h: Host,
    mesh: Rc<Welded>,
    views: RefCell<HashMap<String, (View, Slab)>>,
    view: RefCell<String>,
    slice: RefCell<Option<stlslice::Slice>>,
    feat: RefCell<Option<(String, Value)>>,
    base: RefCell<Option<HtmlCanvasElement>>,
    fit: Cell<Option<Fit>>,
    pending: Cell<bool>,
    ov: Element,
    c3: HtmlCanvasElement,
    c2: HtmlCanvasElement,
    slider: HtmlInputElement,
    hval: HtmlElement,
    scale: HtmlInputElement,
    holes: HtmlInputElement,
    info: HtmlElement,
    warn: HtmlElement,
    insert: web_sys::HtmlButtonElement,
    featc: HtmlInputElement,
}

impl St {
    fn with_vc<R>(&self, f: impl FnOnce(&View, &Slab) -> R) -> Option<R> {
        let v = self.view.borrow().clone();
        let mut m = self.views.borrow_mut();
        if !m.contains_key(&v) {
            let vc = stlslice::view_coords(&self.mesh, &v).ok()?;
            let slab = stlslice::slab_index(&self.mesh, &vc);
            m.insert(v.clone(), (vc, slab));
        }
        let (vc, slab) = &m[&v];
        Some(f(vc, slab))
    }
    fn min_max_w(&self) -> (f64, f64) {
        self.with_vc(|vc, _| (vc.min_w, vc.max_w)).unwrap_or((0.0, 0.0))
    }
    fn height_from_slider(&self) -> f64 {
        let (lo, hi) = self.min_max_w();
        lo + (hi - lo) * (js_sys::parse_int(&self.slider.value(), 10) / 1000.0)
    }
    fn set_slider_to_height(&self, h: f64) {
        let (lo, hi) = self.min_max_w();
        let span = hi - lo;
        let v = if span > 0.0 {
            crate::jsmath::js_round(((h - lo) / span) * 1000.0)
        } else {
            500.0
        };
        self.slider.set_value(&jstr(&v.into()));
    }
    fn pct(&self) -> f64 {
        pf_or(&self.scale.value(), 100.0)
    }

    /// Ansicht „Automatisch zerlegen“: erkannt wird einmal je Ansicht
    fn features(&self) -> Value {
        let v = self.view.borrow().clone();
        if let Some((fv, f)) = self.feat.borrow().as_ref() {
            if *fv == v {
                return f.clone();
            }
        }
        let f = self
            .with_vc(|vc, slab| stlslice::recognize_features(&self.mesh, vc, slab))
            .unwrap_or(Value::Null);
        *self.feat.borrow_mut() = Some((v, f.clone()));
        f
    }

    // ---- 3D-Bild ----
    fn set_view_picture(&self) {
        let (w, h) = (self.c3.width() as usize, self.c3.height() as usize);
        let Some((fit, px)) = self.with_vc(|vc, _| stlshade::shade(&self.mesh, vc, w, h)) else {
            return;
        };
        self.fit.set(Some(fit));
        // Bild in doppelter Größe auf die Leinwand-Größe verkleinern (glatte Kanten)
        let doc = web_sys::window().and_then(|w| w.document());
        let mk = |cw: u32, ch: u32| -> Option<HtmlCanvasElement> {
            let c: HtmlCanvasElement = doc.as_ref()?.create_element("canvas").ok()?.dyn_into().ok()?;
            c.set_width(cw);
            c.set_height(ch);
            Some(c)
        };
        let (Some(big), Some(base)) = (mk(w as u32 * 2, h as u32 * 2), mk(w as u32, h as u32)) else {
            return;
        };
        let ctx2 = |c: &HtmlCanvasElement| {
            c.get_context("2d")
                .ok()
                .flatten()
                .and_then(|x| x.dyn_into::<CanvasRenderingContext2d>().ok())
        };
        if let (Some(bc), Ok(img)) = (
            ctx2(&big),
            web_sys::ImageData::new_with_u8_clamped_array_and_sh(Clamped(&px), w as u32 * 2, h as u32 * 2),
        ) {
            let _ = bc.put_image_data(&img, 0.0, 0.0);
        }
        if let Some(c) = ctx2(&base) {
            c.set_image_smoothing_enabled(true);
            let _ = Reflect::set(&c, &"imageSmoothingQuality".into(), &"high".into());
            let _ = c.draw_image_with_html_canvas_element_and_dw_and_dh(&big, 0.0, 0.0, w as f64, h as f64);
        }
        *self.base.borrow_mut() = Some(base);
    }
    fn draw3d(&self, s: Option<&Loops>) {
        let Some(ctx) = self
            .c3
            .get_context("2d")
            .ok()
            .flatten()
            .and_then(|x| x.dyn_into::<CanvasRenderingContext2d>().ok())
        else {
            return;
        };
        let base = self.base.borrow();
        let (Some(base), Some(fit)) = (base.as_ref(), self.fit.get()) else {
            return;
        };
        let _ = ctx.draw_image_with_html_canvas_element(base, 0.0, 0.0);
        let Some(s) = s else { return };
        // Schnittlinien über das fertige Bild: Rust malt sie, sonst das 2D-Bild selbst
        let rec = self.h.call("smallBegin", &[]);
        if rec.is_truthy() {
            lines3d(&Cx(rec), s, fit);
            if !self.h.call("smallPaint", &[self.c3.clone().into(), 1.into()]).is_truthy() {
                lines3d(&Cx(ctx.into()), s, fit);
            }
        } else {
            lines3d(&Cx(ctx.into()), s, fit);
        }
    }

    // ---- 2D-Bild ----
    fn render2d(self: &Rc<Self>, s: Option<Rc<Loops>>, pct: f64) {
        if self.c2.get_context("2d").ok().flatten().is_none() {
            return;
        }
        let me = self.clone();
        let s2 = s.clone();
        let again = Closure::once_into_js(move || me.render2d(s2, pct));
        let sm = self.h.call("smallStart", &[self.c2.clone().into(), 1.into(), again]);
        let ctx = Cx(get(&sm, "ctx"));
        paint2d(&self.h, &ctx, self.c2.width() as f64, self.c2.height() as f64, s.as_deref(), pct);
        if let Ok(end) = get(&sm, "end").dyn_into::<Function>() {
            let _ = end.call0(&sm);
        }
    }

    fn update(self: &Rc<Self>) {
        self.pending.set(false);
        if self.featc.checked() {
            return self.update_features();
        }
        let hgt = self.height_from_slider();
        let Some(slice) = self.with_vc(|vc, slab| stlslice::slice_mesh(&self.mesh, vc, slab, hgt)) else {
            return;
        };
        let (lo, _) = self.min_max_w();
        self.hval
            .set_text_content(Some(&self.h.tv("stl.aboveBed", &[("v", fixed(hgt - lo, 2).into())])));
        let shown = Rc::new(loops_of(&slice, self.holes.checked()));
        let pct = self.pct();
        self.draw3d(Some(&loops_of(&slice, true)));
        self.render2d(Some(shown), pct);
        let f = pct / 100.0;
        let h = &self.h;
        let fmt_len = |v: f64| jstr(&h.call("fmtLen", &[v.into(), 2.into()]));
        let info = if slice.loops.is_empty() {
            h.t("stl.noContour")
        } else {
            format!(
                r#"<b style="color:#3aa0ff">{}</b> {}, <b style="color:var(--lt-amber, #ffc107)">{}</b> {}{}<br>{}: {} × {} {}"#,
                slice.outer_count,
                h.t("stl.outer"),
                slice.hole_count,
                h.t("stl.holesCount"),
                if slice.open_count > 0 {
                    format!(r#", <b style="color:#ff4d4d">{}</b> {}"#, slice.open_count, h.t("stl.open"))
                } else {
                    String::new()
                },
                h.t("stl.size"),
                fmt_len((slice.max_u - slice.min_u) * f),
                fmt_len((slice.max_v - slice.min_v) * f),
                jstr(&h.call("unitName", &[]))
            )
        };
        self.info.set_inner_html(&info);
        let ws = self.warn.style();
        if slice.open_count > 0 {
            let _ = ws.set_property("display", "block");
            self.warn
                .set_text_content(Some(&h.tv("stl.openWarning", &[("n", (slice.open_count as u32).into())])));
        } else {
            let _ = ws.set_property("display", "none");
        }
        self.insert.set_disabled(slice.loops.is_empty());
        *self.slice.borrow_mut() = Some(slice);
    }

    /// alle erkannten Formen zeigen, Höhe spielt keine Rolle
    fn update_features(self: &Rc<Self>) {
        let f = self.features();
        let pct = self.pct();
        let k = pct / 100.0;
        let feats: Vec<Value> = f.get("features").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        let kind = |x: &Value| x.get("kind").and_then(|k| k.as_str()).unwrap_or("").to_string();
        let (_, max_w) = self.min_max_w();
        let shown = Loops {
            height: max_w,
            loops: feats
                .iter()
                .map(|x| {
                    let pts = x
                        .get("points")
                        .and_then(|p| p.as_array())
                        .map(|a| a.iter().map(|p| (num_or(p, "u", 0.0), num_or(p, "v", 0.0))).collect())
                        .unwrap_or_default();
                    (pts, true, kind(x) != "outside")
                })
                .collect(),
            min_u: num_or(&f, "minU", f64::INFINITY),
            max_u: num_or(&f, "maxU", f64::NEG_INFINITY),
            min_v: num_or(&f, "minV", f64::INFINITY),
            max_v: num_or(&f, "maxV", f64::NEG_INFINITY),
        };
        self.render2d(Some(Rc::new(shown)), pct);
        let n = |k2: &str| feats.iter().filter(|x| kind(x) == k2).count() as u32;
        // Taschentiefen: auf 2 Stellen, jede nur einmal, aufsteigend
        let mut depths: Vec<f64> = vec![];
        for x in feats.iter().filter(|x| kind(x) == "pocket") {
            let d = js_sys::parse_float(&fixed(num_or(x, "depth", f64::NAN) * k, 2));
            if !depths.iter().any(|e| *e == d || (e.is_nan() && d.is_nan())) {
                depths.push(d);
            }
        }
        depths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        self.hval.set_text_content(Some("–"));
        let h = &self.h;
        let info = if feats.is_empty() {
            h.t("stl.noContour")
        } else {
            let mut s = h.tv(
                "stl.featInfo",
                &[
                    ("o", n("outside").into()),
                    ("h", n("inside").into()),
                    ("p", n("pocket").into()),
                    ("t", fixed(num_or(&f, "thickness", f64::NAN) * k, 2).into()),
                ],
            );
            if !depths.is_empty() {
                let d: Vec<String> = depths.iter().map(|x| jstr(&(*x).into())).collect();
                s += &format!("<br>{}", h.tv("stl.featDepths", &[("d", d.join(" / ").into())]));
            }
            s
        };
        self.info.set_inner_html(&info);
        let cnt = |k: &str| num_or(&f, k, 0.0);
        let warn: Vec<String> = [
            (cnt("steps") != 0.0).then(|| h.tv("stl.featSteps", &[("n", cnt("steps").into())])),
            (cnt("fromBelow") != 0.0).then(|| h.tv("stl.featBelow", &[("n", cnt("fromBelow").into())])),
            (cnt("open") != 0.0).then(|| h.tv("stl.openWarning", &[("n", cnt("open").into())])),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
        let warn = warn.join(" ");
        let _ = self
            .warn
            .style()
            .set_property("display", if warn.is_empty() { "none" } else { "block" });
        self.warn.set_text_content(Some(&warn));
        self.insert.set_disabled(feats.is_empty());
    }

    fn schedule(self: &Rc<Self>) {
        if self.pending.get() {
            return;
        }
        self.pending.set(true);
        let me = self.clone();
        let cb = Closure::once_into_js(move || me.update());
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(cb.unchecked_ref());
        }
    }

    fn apply_view(self: &Rc<Self>, v: &str) {
        *self.view.borrow_mut() = v.to_string();
        self.set_view_picture();
        let best = self
            .with_vc(|vc, slab| stlslice::find_best_height(&self.mesh, vc, slab, 40))
            .unwrap_or(f64::NAN);
        self.set_slider_to_height(best);
        self.update();
    }

    fn close(&self) {
        self.ov.remove();
    }
}

/// rote Schnittlinien auf dem 3D-Bild
fn lines3d(ctx: &Cx, s: &Loops, fit: Fit) {
    let az = (-35.0 * std::f64::consts::PI) / 180.0;
    let el = (35.0 * std::f64::consts::PI) / 180.0;
    let (ca, sa, ce, se) = (cos(az), sin(az), cos(el), sin(el));
    let w = s.height - fit.cw;
    let p = |pu: f64, pv: f64| {
        let (u, v) = (pu - fit.cu, pv - fit.cv);
        let (u1, v1) = (u * ca - v * sa, u * sa + v * ca);
        (fit.cx + u1 * fit.scale, fit.cy - (w * ce + v1 * se) * fit.scale)
    };
    ctx.call("save", &[]);
    ctx.set("strokeStyle", "#ff4d4d".into());
    ctx.set("lineWidth", 2.into());
    for (pts, closed, _) in &s.loops {
        ctx.call("beginPath", &[]);
        for (i, (u, v)) in pts.iter().enumerate() {
            let (x, y) = p(*u, *v);
            ctx.call(if i == 0 { "moveTo" } else { "lineTo" }, &[x.into(), y.into()]);
        }
        if *closed {
            ctx.call("closePath", &[]);
        }
        ctx.call("stroke", &[]);
    }
    ctx.call("restore", &[]);
}

/// die 2D-Konturen eingepasst, mit Maßen
fn paint2d(h: &Host, ctx: &Cx, w: f64, hh: f64, s: Option<&Loops>, pct: f64) {
    ctx.set("fillStyle", "#121216".into());
    ctx.call("fillRect", &[0.into(), 0.into(), w.into(), hh.into()]);
    let Some(s) = s.filter(|s| !s.loops.is_empty()) else {
        ctx.set("fillStyle", "#888".into());
        ctx.set("font", "13px sans-serif".into());
        ctx.set("textAlign", "center".into());
        ctx.call("fillText", &[h.t("stl.noContour").into(), (w / 2.0).into(), (hh / 2.0).into()]);
        return;
    };
    let (span_u, span_v) = (s.max_u - s.min_u, s.max_v - s.min_v);
    let pad = 28.0;
    let sc = ((w - pad * 2.0) / span_u.max(1e-6)).min((hh - pad * 2.0) / span_v.max(1e-6));
    let (ox, oy) = ((w - span_u * sc) / 2.0, (hh + span_v * sc) / 2.0);
    let x = |u: f64| ox + (u - s.min_u) * sc;
    let y = |v: f64| oy - (v - s.min_v) * sc;
    let path = |pts: &Vec<(f64, f64)>| {
        for (i, (u, v)) in pts.iter().enumerate() {
            ctx.call(if i == 0 { "moveTo" } else { "lineTo" }, &[x(*u).into(), y(*v).into()]);
        }
    };
    // Fläche leicht füllen (Löcher bleiben frei)
    ctx.call("save", &[]);
    ctx.call("beginPath", &[]);
    for (pts, closed, _) in &s.loops {
        if !closed {
            continue;
        }
        path(pts);
        ctx.call("closePath", &[]);
    }
    ctx.set("fillStyle", "rgba(0, 122, 204, 0.18)".into());
    ctx.call("fill", &["evenodd".into()]);
    ctx.call("restore", &[]);
    for (pts, closed, hole) in &s.loops {
        ctx.call("beginPath", &[]);
        path(pts);
        if *closed {
            ctx.call("closePath", &[]);
        }
        ctx.set(
            "strokeStyle",
            (if !closed {
                "#ff4d4d"
            } else if *hole {
                "#ffc107"
            } else {
                "#3aa0ff"
            })
            .into(),
        );
        ctx.set("lineWidth", 1.6.into());
        ctx.call("stroke", &[]);
    }
    // Maße
    let f = pct / 100.0;
    let fmt = |v: f64| h.call("fmtLenU", &[v.into(), 2.into()]);
    ctx.set("fillStyle", "#cfcfe0".into());
    ctx.set("font", "12px monospace".into());
    ctx.set("textAlign", "center".into());
    ctx.call("fillText", &[fmt(span_u * f), (w / 2.0).into(), (hh - 8.0).into()]);
    ctx.call("save", &[]);
    ctx.call("translate", &[12.into(), (hh / 2.0).into()]);
    ctx.call("rotate", &[(-std::f64::consts::PI / 2.0).into()]);
    ctx.call("fillText", &[fmt(span_v * f), 0.into(), 0.into()]);
    ctx.call("restore", &[]);
}

fn html(h: &Host, file: &str, size: &[String], cam3d: bool, re: bool) -> String {
    let t = |k: &str| h.t(k);
    let sz: Vec<String> = size
        .iter()
        .map(|s| jstr(&h.call("fmtLenShort", &[js_sys::parse_float(s).into(), 2.into()])))
        .collect();
    let views: String = VIEWS
        .iter()
        .map(|v| {
            format!(
                r#"<button class="stl-view-btn{}" data-view="{v}">{}</button>"#,
                if *v == "top" { " active" } else { "" },
                t(&format!("stl.view.{v}"))
            )
        })
        .collect();
    let cam = if re || !cam3d {
        String::new()
    } else {
        format!(
            r#"<button id="stl-cam3d" class="stl-btn-cancel" data-tip="{}">🏔 {}</button>"#,
            esc(&t("c3d.openTip")),
            t("c3d.open")
        )
    };
    format!(
        r#"
    <div class="stl-dlg">
      <div class="stl-dlg-head">
        <h3>📐 {title}</h3>
        <span class="stl-dlg-file">{file} · {size} {unit}</span>
      </div>

      <div class="stl-dlg-cols">
        <div class="stl-dlg-col">
          <div class="stl-dlg-label">{step1}</div>
          <canvas id="stl-3d" width="330" height="250"></canvas>
          <div class="stl-dlg-views">
            {views}
          </div>
        </div>

        <div class="stl-dlg-col">
          <div class="stl-dlg-label">{step2}</div>
          <canvas id="stl-2d" width="330" height="250"></canvas>
          <div id="stl-info" class="stl-dlg-info"></div>
        </div>
      </div>

      <div class="stl-dlg-label" style="margin-top:12px;">{step3}</div>
      <div class="stl-dlg-row">
        <input type="range" id="stl-height" min="0" max="1000" step="1" value="500" style="flex:1;">
        <span id="stl-height-val" class="stl-dlg-mono">–</span>
      </div>
      <div class="stl-dlg-row">
        <button class="stl-small-btn" data-h="auto" data-tip="{autotip}">✨ {auto}</button>
        <button class="stl-small-btn" data-h="0.02">{hb}</button>
        <button class="stl-small-btn" data-h="0.5">{hm}</button>
        <button class="stl-small-btn" data-h="0.98">{ht}</button>
        <span style="flex:1"></span>
        <label class="stl-dlg-mono">{scale} <input type="number" id="stl-scale" value="100" min="1" step="1" style="width:64px;"> %</label>
      </div>
      <label class="stl-dlg-check"><input type="checkbox" id="stl-holes" checked> {holes}</label>
      <label class="stl-dlg-check" data-tip="{feattip}"><input type="checkbox" id="stl-feat"> 🧩 {feat}</label>

      <div id="stl-warning" class="stl-dlg-warn" style="display:none;"></div>

      <div class="stl-dlg-row" style="margin-top:14px;">
        <button id="stl-cancel" class="stl-btn-cancel">{cancel}</button>
        {cam}
        {more}
        <button id="stl-insert" class="stl-btn-ok">✔ {ok}</button>
      </div>
    </div>

    <style>
      #stl-dialog-overlay {{ position: fixed; inset: 0; z-index: 5000; background: rgba(0,0,0,0.75);
        display: flex; align-items: center; justify-content: center; font-family: var(--font-ui, sans-serif); }}
      .stl-dlg {{ background: var(--bg-panel, #1f1f26); border: 1px solid var(--border-color, #35353f);
        border-radius: 12px; padding: 18px; width: 720px; max-width: 96vw; max-height: 96vh; overflow: auto;
        color: var(--text-main, #e6e6ee); box-shadow: 0 20px 60px rgba(0,0,0,0.7); }}
      .stl-dlg-head {{ display: flex; align-items: baseline; gap: 12px; flex-wrap: wrap; margin-bottom: 12px; }}
      .stl-dlg-head h3 {{ margin: 0; font-size: 1.1rem; }}
      .stl-dlg-file {{ font-family: monospace; font-size: 0.78rem; color: var(--text-muted, #9a9aae); }}
      .stl-dlg-cols {{ display: flex; gap: 14px; flex-wrap: wrap; }}
      .stl-dlg-col {{ flex: 1; min-width: 300px; display: flex; flex-direction: column; gap: 6px; }}
      .stl-dlg-col canvas {{ width: 100%; height: auto; border: 1px solid var(--border-color, #35353f); border-radius: 8px; background: #121216; }}
      .stl-dlg-label {{ font-size: 0.8rem; font-weight: 700; color: var(--text-muted, #9a9aae); }}
      .stl-dlg-views {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; }}
      .stl-view-btn, .stl-small-btn {{ padding: 7px 4px; border-radius: 6px; background: var(--bg-panel-2, #26262f);
        border: 1px solid var(--border-color, #35353f); color: var(--text-main, #e6e6ee); font-size: 0.8rem; font-weight: 600; cursor: pointer; }}
      .stl-small-btn {{ padding: 5px 10px; }}
      .stl-view-btn:hover, .stl-small-btn:hover {{ border-color: var(--accent-color, #6d4aff); }}
      .stl-view-btn.active {{ background: var(--accent-color, #6d4aff); border-color: var(--accent-color, #6d4aff); color: #fff; }}
      .stl-dlg-row {{ display: flex; align-items: center; gap: 8px; margin-top: 6px; flex-wrap: wrap; }}
      .stl-dlg-mono {{ font-family: monospace; font-size: 0.8rem; color: var(--text-main, #e6e6ee); }}
      .stl-dlg-info {{ font-size: 0.8rem; line-height: 1.5; }}
      .stl-dlg-check {{ display: flex; gap: 6px; align-items: center; font-size: 0.8rem; margin-top: 8px; }}
      .stl-dlg-warn {{ margin-top: 10px; padding: 8px 10px; border-radius: 6px; font-size: 0.8rem;
        background: rgba(255, 77, 77, 0.12); border: 1px solid rgba(255, 77, 77, 0.5); color: var(--lt-red, #ffb3b3); }}
      .stl-btn-cancel {{ flex: 1; padding: 9px; border-radius: 6px; border: 1px solid var(--border-color, #35353f);
        background: transparent; color: var(--text-muted, #9a9aae); cursor: pointer; }}
      .stl-btn-ok {{ flex: 2; padding: 9px; border-radius: 6px; border: none; font-weight: 700; cursor: pointer;
        background: var(--accent-color, #6d4aff); color: #fff; }}
      .stl-btn-ok:disabled {{ opacity: 0.4; cursor: not-allowed; }}
    </style>
  "#,
        title = t("stl.title"),
        file = esc(file),
        size = sz.join(" × "),
        unit = jstr(&h.call("unitName", &[])),
        step1 = t("stl.step1"),
        step2 = t("stl.step2"),
        step3 = t("stl.step3"),
        autotip = t("stl.autoTip"),
        auto = t("stl.auto"),
        hb = t("stl.hBottom"),
        hm = t("stl.hMiddle"),
        ht = t("stl.hTop"),
        scale = t("stl.scale"),
        holes = t("stl.holes"),
        feattip = esc(&t("stl.autoFeatTip")),
        feat = t("stl.autoFeat"),
        cancel = t("dlg.cancel"),
        more = if re {
            String::new()
        } else {
            format!(
                r#"<button id="stl-layers" class="stl-btn-cancel" data-tip="{}">📚 {}</button><button id="stl-edit" class="stl-btn-cancel" data-tip="{}">🔧 {}</button>"#,
                esc(&t("stl.lay.openTip")),
                t("stl.lay.btn"),
                esc(&t("mesh.btnTip")),
                t("mesh.btn")
            )
        },
        ok = t(if re { "reimp.compare" } else { "stl.insert" }),
    )
}

fn json_to_js(v: &Value) -> JsValue {
    js_sys::JSON::parse(&v.to_string()).unwrap_or(JsValue::NULL)
}

/// 3D-Import-Fenster öffnen.
/// host: { t, fileName, size: [x, y, z] (Texte), mesh: { x, y, z, tris, vertexCount, triangleCount }, mill, re (neu einlesen?),
///   start (Einstellungen vom letzten Mal oder null), fmtLen, fmtLenShort, fmtLenU, unitName, smallBegin, smallPaint, smallStart,
///   cam3d(view), insert({ feat, view, pct, holes, minW, slice | features, isOpen(), close() }) }
#[wasm_bindgen]
pub fn stl_open(host: JsValue) -> Result<(), JsValue> {
    let h = Host(host);
    let d = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    if let Some(e) = d.get_element_by_id("stl-dialog-overlay") {
        e.remove();
    }
    let m = get(&h.0, "mesh");
    let (nv, nt) = (
        get(&m, "vertexCount").as_f64().unwrap_or(0.0) as usize,
        get(&m, "triangleCount").as_f64().unwrap_or(0.0) as usize,
    );
    let f64s = |k: &str| -> Vec<f64> {
        let a = js_sys::Float64Array::new(&get(&m, k)).to_vec();
        a.into_iter().take(nv).collect()
    };
    let tris: Vec<u32> = js_sys::Uint32Array::new(&get(&m, "tris"))
        .to_vec()
        .into_iter()
        .take(nt * 3)
        .collect();
    if tris.iter().any(|&t| t as usize >= nv) {
        return Err("stl_open: corner out of range".into());
    }
    let mesh = Rc::new(Welded {
        x: f64s("x"),
        y: f64s("y"),
        z: f64s("z"),
        tris,
    });
    let re = get(&h.0, "re").is_truthy();
    let size: Vec<String> = arr(&get(&h.0, "size")).iter().map(jstr).collect();
    let file = jstr(&get(&h.0, "fileName"));

    let ov = d.create_element("div")?;
    ov.set_id("stl-dialog-overlay");
    ov.set_inner_html(&html(&h, &file, &size, get(&h.0, "mill").is_truthy(), re));
    d.body().ok_or("no body")?.append_child(&ov)?;
    let q = |sel: &str| -> Result<JsValue, JsValue> { Ok(ov.query_selector(sel)?.ok_or(JsValue::from_str(sel))?.into()) };
    let st = Rc::new(St {
        h: h.clone(),
        mesh,
        views: RefCell::new(HashMap::new()),
        view: RefCell::new("top".into()),
        slice: RefCell::new(None),
        feat: RefCell::new(None),
        base: RefCell::new(None),
        fit: Cell::new(None),
        pending: Cell::new(false),
        ov: ov.clone(),
        c3: q("#stl-3d")?.dyn_into()?,
        c2: q("#stl-2d")?.dyn_into()?,
        slider: q("#stl-height")?.dyn_into()?,
        hval: q("#stl-height-val")?.dyn_into()?,
        scale: q("#stl-scale")?.dyn_into()?,
        holes: q("#stl-holes")?.dyn_into()?,
        info: q("#stl-info")?.dyn_into()?,
        warn: q("#stl-warning")?.dyn_into()?,
        insert: q("#stl-insert")?.dyn_into()?,
        featc: q("#stl-feat")?.dyn_into()?,
    });
    let on = |el: &web_sys::EventTarget, ev: &str, f: Box<dyn Fn(web_sys::Event)>| -> Result<(), JsValue> {
        let cb = Closure::<dyn Fn(web_sys::Event)>::wrap(f);
        el.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref())?;
        cb.forget();
        Ok(())
    };

    {
        let s = st.clone();
        on(
            &st.featc,
            "change",
            Box::new(move |_| {
                let c = s.featc.checked();
                s.slider.set_disabled(c);
                s.holes.set_disabled(c);
                s.update();
            }),
        )?;
    }
    // Ansicht wählen
    let btns = ov.query_selector_all(".stl-view-btn")?;
    for i in 0..btns.length() {
        let Some(b) = btns.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
            continue;
        };
        let (s, b2) = (st.clone(), b.clone());
        on(
            &b,
            "click",
            Box::new(move |_| {
                if let Ok(all) = s.ov.query_selector_all(".stl-view-btn") {
                    for j in 0..all.length() {
                        if let Some(x) = all.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                            let _ = x.class_list().remove_1("active");
                        }
                    }
                }
                let _ = b2.class_list().add_1("active");
                s.apply_view(&b2.dataset().get("view").unwrap_or_default());
            }),
        )?;
    }
    // Höhe: automatisch, unten, Mitte, oben
    let small = ov.query_selector_all(".stl-small-btn")?;
    for i in 0..small.length() {
        let Some(b) = small.item(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) else {
            continue;
        };
        let (s, b2) = (st.clone(), b.clone());
        on(
            &b,
            "click",
            Box::new(move |_| {
                let hv = b2.dataset().get("h").unwrap_or_default();
                if hv == "auto" {
                    let best = s
                        .with_vc(|vc, slab| stlslice::find_best_height(&s.mesh, vc, slab, 40))
                        .unwrap_or(f64::NAN);
                    s.set_slider_to_height(best);
                } else {
                    let v = crate::jsmath::js_round(js_sys::parse_float(&hv) * 1000.0);
                    s.slider.set_value(&jstr(&v.into()));
                }
                s.update();
            }),
        )?;
    }
    for (el, ev) in [(&st.slider, "input"), (&st.scale, "input"), (&st.holes, "change")] {
        let s = st.clone();
        on(el, ev, Box::new(move |_| s.schedule()))?;
    }
    {
        let s = st.clone();
        on(&q("#stl-cancel")?.dyn_into()?, "click", Box::new(move |_| s.close()))?;
    }
    {
        let s = st.clone();
        on(
            &ov,
            "mousedown",
            Box::new(move |e| {
                if e.target().is_some_and(|t| t == *s.ov.unchecked_ref::<web_sys::EventTarget>()) {
                    s.close();
                }
            }),
        )?;
    }
    // 3D-Fräsen: ganzes Modell in der gewählten Blickrichtung an den 3D-Dialog geben
    if let Some(b) = ov.query_selector("#stl-cam3d")? {
        let s = st.clone();
        on(
            &b,
            "click",
            Box::new(move |_| {
                s.close();
                s.h.call("cam3d", &[s.view.borrow().as_str().into()]);
            }),
        )?;
    }
    // Modell reparieren und bearbeiten
    if let Some(b) = ov.query_selector("#stl-edit")? {
        let s = st.clone();
        on(
            &b,
            "click",
            Box::new(move |_| {
                // das Import-Fenster bleibt darunter offen, bis „Übernehmen“ es durch das neue Modell ersetzt
                let s2 = s.clone();
                let close = Closure::once_into_js(move || s2.close());
                s.h.call("edit", &[close]);
            }),
        )?;
    }
    // In Schichten (Laser): Modell in Platten der Materialdicke
    if let Some(b) = ov.query_selector("#stl-layers")? {
        let s = st.clone();
        on(
            &b,
            "click",
            Box::new(move |_| {
                let Ok(view) = stlslice::view_coords(&s.mesh, &s.view.borrow()) else { return };
                let s2 = s.clone();
                let r = crate::stllayw::open(crate::stllayw::Ask {
                    host: get(&s.h.0, "full"),
                    file: get(&s.h.0, "fileName"),
                    mesh: s.mesh.clone(),
                    view: Rc::new(view),
                    scale: s.pct() / 100.0,
                    done: Box::new(move || s2.close()),
                });
                if let Err(e) = r {
                    s.h.log(&jstr(&e));
                }
            }),
        )?;
    }
    // Einfügen (oder beim Neu-Einlesen: vergleichen)
    {
        let s = st.clone();
        on(
            &st.insert,
            "click",
            Box::new(move |_| {
                let job = Object::new();
                let set = |k: &str, v: JsValue| {
                    let _ = Reflect::set(&job, &k.into(), &v);
                };
                let feat = s.featc.checked();
                set("feat", feat.into());
                set("view", s.view.borrow().as_str().into());
                set("pct", s.pct().into());
                set("holes", s.holes.checked().into());
                set("minW", s.min_max_w().0.into());
                if feat {
                    let mut f = s.features();
                    // leere Ränder: wie recognizeFeatures (null → unendlich) übergeben
                    let fj = json_to_js(&f.take());
                    for (k, dflt) in [
                        ("minU", f64::INFINITY),
                        ("minV", f64::INFINITY),
                        ("maxU", f64::NEG_INFINITY),
                        ("maxV", f64::NEG_INFINITY),
                    ] {
                        if get(&fj, k).is_null() || get(&fj, k).is_undefined() {
                            let _ = Reflect::set(&fj, &k.into(), &dflt.into());
                        }
                    }
                    set("features", fj);
                } else {
                    let sl = s.slice.borrow();
                    let Some(sl) = sl.as_ref().filter(|x| !x.loops.is_empty()) else {
                        return;
                    };
                    let sj = json_to_js(&serde_json::to_value(sl).unwrap_or(Value::Null));
                    for (k, v) in [("minU", sl.min_u), ("minV", sl.min_v), ("maxU", sl.max_u), ("maxV", sl.max_v)] {
                        let _ = Reflect::set(&sj, &k.into(), &v.into());
                    }
                    set("slice", sj);
                }
                let s1 = s.clone();
                let is_open = Closure::<dyn Fn() -> bool>::new(move || s1.ov.is_connected());
                let s2 = s.clone();
                let close = Closure::<dyn Fn()>::new(move || s2.close());
                set("isOpen", is_open.as_ref().clone());
                set("close", close.as_ref().clone());
                is_open.forget();
                close.forget();
                s.h.call("insert", &[job.into()]);
            }),
        )?;
    }

    // Start: Ansicht „Oben“ mit automatisch gesuchter Höhe
    st.apply_view("top");
    // Neu einlesen: wie beim letzten Mal
    let start = get(&h.0, "start");
    if start.is_truthy() {
        let v = jstr(&get(&start, "v"));
        if let Ok(all) = ov.query_selector_all(".stl-view-btn") {
            for j in 0..all.length() {
                if let Some(x) = all.item(j).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                    let _ = x
                        .class_list()
                        .toggle_with_force("active", x.dataset().get("view").as_deref() == Some(v.as_str()));
                }
            }
        }
        st.scale.set_value(&jstr(&get(&start, "p")));
        st.holes.set_checked(get(&start, "holes").is_truthy());
        st.apply_view(&v);
        let feat = get(&start, "feat").is_truthy();
        if !feat {
            let (lo, _) = st.min_max_w();
            st.set_slider_to_height(lo + get(&start, "h").as_f64().unwrap_or(f64::NAN));
        }
        if feat {
            st.featc.set_checked(true);
            let _ = st.featc.dispatch_event(&web_sys::Event::new("change")?);
        } else {
            st.update();
        }
    }
    Ok(())
}
