//! FANG (EINRASTEN) IN RUST – vorher snapPoint/snapAngle in src/editor/snap.ts.
//!
//! Die Maus springt auf Endpunkte, Mittelpunkte, Kreismitten, Viertelpunkte, Schnittpunkte, Lot- und Tangentenpunkte
//! (die beiden nur beim Zeichnen vom letzten Punkt aus) oder auf das Raster. Schnitt-, Lot-, Tangenten- und Viertelpunkte
//! rechnet snapgeom.rs (über `snap_check`). Bei gleichem Abstand gewinnt, was zuerst geprüft wird.
//! Gerechnet wird mit Math.* aus dem Browser, damit jeder Fangpunkt aufs Bit wie vorher herauskommt.
use crate::edcmd::jnum;
use crate::fixw::{get, obj};
use crate::gglue::*;
use js_sys::{Array, Math, Reflect, Set};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

const SNAP_PX: f64 = 10.0; // Fangradius in Bildschirm-Pixeln
const MAX_POINTS_PER_SHAPE: f64 = 4000.0;

struct Best {
    x: f64,
    y: f64,
    kind: &'static str,
    d: f64,
    wx: f64,
    wy: f64,
}
impl Best {
    fn consider(&mut self, x: f64, y: f64, kind: &'static str) {
        let (dx, dy) = (x - self.wx, y - self.wy);
        // hypot ist nie kleiner als der größere Betrag: dann kann der Punkt nicht gewinnen (spart den Aufruf)
        if dx.abs() >= self.d || dy.abs() >= self.d {
            return;
        }
        let d = Math::hypot(dx, dy);
        if d < self.d {
            self.d = d;
            self.x = x;
            self.y = y;
            self.kind = kind;
        }
    }
    fn pt(&mut self, p: &JsValue, kind: &'static str) {
        self.consider(jnum(&get(p, "x")), jnum(&get(p, "y")), kind);
    }
}

fn num(o: &JsValue, k: &str) -> f64 {
    jnum(&get(o, k))
}
thread_local! {
    static KX: JsValue = JsValue::from_str("x");
    static KY: JsValue = JsValue::from_str("y");
}
/// `p.x`, `p.y` eines Punkts (Schlüssel nur einmal gebaut: läuft für jeden Punkt bei jeder Mausbewegung)
fn xy(p: &JsValue) -> (f64, f64) {
    let g = |k: &JsValue| jnum(&Reflect::get(p, k).unwrap_or(JsValue::UNDEFINED));
    (KX.with(g), KY.with(g))
}

/// `Array.isArray(v) && v.every(q => q && Number.isFinite(q.x) && Number.isFinite(q.y))`
fn ok_pts(v: &JsValue) -> bool {
    Array::is_array(v)
        && Array::from(v).iter().all(|q| {
            q.is_truthy() && get(&q, "x").as_f64().is_some_and(f64::is_finite) && get(&q, "y").as_f64().is_some_and(f64::is_finite)
        })
}

fn snap_point(g: &G, wx: f64, wy: f64, exclude: &JsValue, extra: &JsValue, from: &JsValue) -> R<JsValue> {
    let radius = jnum(&g.c("screenDist", &[SNAP_PX.into()])?);
    let mut b = Best { x: wx, y: wy, kind: "none", d: radius, wx, wy };
    let options = g.v("options");
    let ex: Option<Set> = if exclude.is_truthy() { exclude.clone().dyn_into().ok() } else { None };
    let excluded = |s: &JsValue| ex.as_ref().is_some_and(|e| e.has(&get(s, "id")));

    if get(&options, "snapObjects").is_truthy() {
        if !extra.is_undefined() {
            for p in items(extra)?.iter() {
                b.pt(&p, "point");
            }
        }
        let shapes = pget(&g.c("app", &[])?, "shapes")?;
        for s in items(&shapes)?.iter() {
            if excluded(&s) {
                continue;
            }
            let bb = g.c("shapeBounds", &[s.clone()])?;
            if !bb.is_truthy()
                || wx < num(&bb, "minX") - radius
                || wx > num(&bb, "maxX") + radius
                || wy < num(&bb, "minY") - radius
                || wy > num(&bb, "maxY") + radius
            {
                continue;
            }
            let ty = get(&s, "type").as_string().unwrap_or_default();
            if ty == "polyline" {
                let pts = pget(&s, "points")?;
                let n = jnum(&pget(&pts, "length")?);
                if n > MAX_POINTS_PER_SHAPE {
                    continue;
                }
                let pts: Array = pts.unchecked_into();
                let closed = get(&s, "closed").is_truthy();
                let n = n as u32;
                for i in 0..n {
                    let p = pts.get(i);
                    let (px, py) = xy(&p);
                    b.consider(px, py, "point");
                    if n <= 200 && (closed || i < n - 1) {
                        let q = pts.get((i + 1) % n);
                        let (qx, qy) = xy(&q);
                        b.consider((px + qx) / 2.0, (py + qy) / 2.0, "mid");
                    }
                }
            } else if ty == "line" {
                let (x, y, w, h) = (num(&s, "x"), num(&s, "y"), num(&s, "w"), num(&s, "h"));
                b.consider(x, y, "point");
                b.consider(x + w, y + h, "point");
                b.consider(x + w / 2.0, y + h / 2.0, "mid");
            } else if ty == "circle" {
                let (x, y) = (num(&s, "x"), num(&s, "y"));
                let r = Math::abs(num(&s, "w"));
                b.consider(x, y, "center");
                b.consider(x + r, y, "quad");
                b.consider(x - r, y, "quad");
                b.consider(x, y + r, "quad");
                b.consider(x, y - r, "quad");
            } else if ty == "arc" {
                let (x, y, w, h) = (num(&s, "x"), num(&s, "y"), num(&s, "w"), num(&s, "h"));
                b.consider(x, y, "point");
                b.consider(x + w, y + h, "point");
                let ag = g.c("arcGeometry", &[s.clone()])?;
                if ag.is_truthy() {
                    b.consider(num(&ag, "cx"), num(&ag, "cy"), "center");
                }
            }
        }

        // Viertelpunkte von Bögen, Schnittpunkte, Lot und Tangente: nur Bausteine nahe der Maus
        let at = obj(&[("x", wx.into()), ("y", wy.into())]);
        let prims = g.c("primsNear", &[shapes, at, radius.into(), exclude.clone(), MAX_POINTS_PER_SHAPE.into()])?;
        let prims = items(&prims)?;
        if prims.length() > 0 {
            let xy: Array = prims.iter().map(|p| g.c("primXY", &[p])).collect::<R<Vec<_>>>()?.into_iter().collect();
            let job = obj(&[("kind", "snap".into()), ("prims", xy.into())]);
            if from.is_truthy() {
                set(&job, "from", obj(&[("x", get(from, "x")), ("y", get(from, "y"))]));
            }
            let r = g.c("rustNow", &["snap_check".into(), obj(&[("job", job)])])?;
            let lists = ["quads", "ints", "perp", "tan"].map(|k| get(&r, k));
            // ohne brauchbare Antwort gibt es diese Fangpunkte nicht
            if r.is_truthy() && lists.iter().all(ok_pts) {
                for (l, kind) in lists.iter().zip(["quad", "int", "perp", "tan"]) {
                    for q in Array::from(l).iter() {
                        b.pt(&q, kind);
                    }
                }
            }
        }
    }

    if b.kind == "none" && get(&options, "snapGrid").is_truthy() {
        let step = Math::max(0.01, jnum(&get(&options, "gridStep"))) * jnum(&g.v("MM"));
        b.x = Math::round(wx / step) * step;
        b.y = Math::round(wy / step) * step;
        b.kind = "grid";
    }
    Ok(obj(&[("x", b.x.into()), ("y", b.y.into()), ("kind", b.kind.into())]))
}

#[wasm_bindgen]
pub fn snap_point_rs(host: JsValue, wx: f64, wy: f64, exclude: JsValue, extra: JsValue, from: JsValue) -> Result<JsValue, JsValue> {
    snap_point(&G(host), wx, wy, &exclude, &extra, &from)
}

/// Richtung auf Winkelschritte einrasten (Shift beim Zeichnen)
#[wasm_bindgen]
pub fn snap_angle_rs(from_x: f64, from_y: f64, x: f64, y: f64, step_deg: f64) -> JsValue {
    let (dx, dy) = (x - from_x, y - from_y);
    let len = Math::hypot(dx, dy);
    if len == 0.0 {
        return obj(&[("x", x.into()), ("y", y.into())]);
    }
    let step = (step_deg * std::f64::consts::PI) / 180.0;
    let a = Math::round(Math::atan2(dy, dx) / step) * step;
    obj(&[("x", (from_x + Math::cos(a) * len).into()), ("y", (from_y + Math::sin(a) * len).into())])
}
