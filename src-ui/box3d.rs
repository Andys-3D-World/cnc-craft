//! 3D-ANSICHT DER BOX-, VOGELHAUS- UND FORMBOX-GENERATOREN, gerechnet von Rust (Schalter „Rust“; wie
//! editor/box3d.ts). Aus den Platten (Lage in der fertigen Kiste) werden Flächen: oben, unten und jede Stirnseite;
//! „Auseinander“ schiebt jede Platte von der Kistenmitte weg. Je Bild dreht Rust die Flächen in den Blick, rechnet
//! ihr Licht und sortiert sie von hinten nach vorne. Das Fenster malt die fertige Liste (über die Aufnahme
//! overlayRec.ts, die wieder Rust zeichnet). Nur Anzeige.

use super::*;
use serde::Deserialize;

type V3 = [f64; 3];

#[derive(Deserialize)]
struct P {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
struct Place {
    o: V3,
    u: V3,
    v: V3,
    n: V3,
}

#[derive(Deserialize)]
struct Wrap {
    #[serde(rename = "loop")]
    ring: Vec<P>,
    z0: f64,
    z1: f64,
}

#[derive(Deserialize)]
struct Panel {
    #[serde(default)]
    pts: Vec<P>,
    #[serde(default)]
    holes: Option<Vec<Vec<P>>>,
    #[serde(default)]
    at: Option<Place>,
    #[serde(default)]
    wrap: Option<Wrap>,
}

struct Face {
    pts: Vec<Vec<V3>>,
    nrm: V3,
    edge: bool,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Länge 1 (Länge 0 bleibt wie sie ist)
fn norm(a: V3) -> V3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Punkt der Platte in der Kiste: Ecke + u·x + v·y + n·s (gleiche Reihenfolge wie im Fenster)
fn world(a: &Place, x: f64, y: f64, s: f64) -> V3 {
    [0, 1, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y + a.n[k] * s)
}

/// Flächen aller Platten; Mitte und Größe aus den nicht verschobenen Punkten
fn build(panels: &[Panel], t: f64, explode: f64) -> (Vec<Face>, V3, f64) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    let mut take = |v: V3| {
        any = true;
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    };
    for p in panels {
        if let Some(a) = &p.at {
            for q in &p.pts {
                take(world(a, q.x, q.y, t / 2.0));
            }
        }
        if let Some(w) = &p.wrap {
            for q in &w.ring {
                take([q.x, q.y, w.z0]);
                take([q.x, q.y, w.z1]);
            }
        }
    }
    if !any {
        return (vec![], [0.0; 3], 1.0);
    }
    let center = [
        (lo[0] + hi[0]) / 2.0,
        (lo[1] + hi[1]) / 2.0,
        (lo[2] + hi[2]) / 2.0,
    ];
    let size = len(sub(hi, lo)) / 2.0;

    let mut faces = vec![];
    for p in panels {
        if let Some(w) = &p.wrap {
            // gebogene Wand: nur die Fläche (ohne Biegeschnitte)
            let n = w.ring.len();
            for i in 0..n {
                let (a, b) = (&w.ring[i], &w.ring[(i + 1) % n]);
                faces.push(Face {
                    pts: vec![vec![
                        [a.x, a.y, w.z0],
                        [b.x, b.y, w.z0],
                        [b.x, b.y, w.z1],
                        [a.x, a.y, w.z1],
                    ]],
                    nrm: norm([b.y - a.y, a.x - b.x, 0.0]),
                    edge: false,
                });
            }
            continue;
        }
        let Some(at) = &p.at else { continue };
        if p.pts.is_empty() {
            continue;
        }
        // Verschiebung beim Auseinanderziehen: von der Kistenmitte zur Plattenmitte
        let n = p.pts.len() as f64;
        let cx = p.pts.iter().fold(0.0, |s, q| s + q.x) / n;
        let cy = p.pts.iter().fold(0.0, |s, q| s + q.y) / n;
        let dir = sub(world(at, cx, cy, t / 2.0), center);
        let dl = len(dir);
        let dl = if dl == 0.0 || dl.is_nan() { 1.0 } else { dl };
        let off = if explode > 0.0 {
            dir.map(|v| (v / dl) * explode * size * 0.6)
        } else {
            [0.0; 3]
        };
        let w = |x: f64, y: f64, s: f64| {
            let v = world(at, x, y, s);
            [v[0] + off[0], v[1] + off[1], v[2] + off[2]]
        };
        let mut rings: Vec<&Vec<P>> = vec![&p.pts];
        if let Some(h) = &p.holes {
            rings.extend(h.iter());
        }
        for s in [0.0, t] {
            faces.push(Face {
                pts: rings
                    .iter()
                    .map(|r| r.iter().map(|q| w(q.x, q.y, s)).collect())
                    .collect(),
                nrm: at.n,
                edge: false,
            });
        }
        // Kanten (Stirnseiten) jeder Kontur
        for r in &rings {
            let m = r.len();
            for i in 0..m {
                let (a, b) = (&r[i], &r[(i + 1) % m]);
                let (a0, b0) = (w(a.x, a.y, 0.0), w(b.x, b.y, 0.0));
                let (b1, a1) = (w(b.x, b.y, t), w(a.x, a.y, t));
                faces.push(Face {
                    pts: vec![vec![a0, b0, b1, a1]],
                    nrm: norm(cross(sub(b0, a0), at.n)),
                    edge: true,
                });
            }
        }
    }
    (faces, center, size * (1.0 + explode * 0.6))
}

#[wasm_bindgen]
pub struct Box3dScene {
    faces: Vec<Face>,
    center: V3,
    radius: f64,
}

#[wasm_bindgen]
impl Box3dScene {
    /// Platten als JSON (pts, holes, at, wrap wie box.ts), Dicke t, Auseinander 0 … 1
    #[wasm_bindgen(constructor)]
    pub fn new(json: &str, t: f64, explode: f64) -> Result<Box3dScene, JsValue> {
        let panels: Vec<Panel> =
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let (faces, center, radius) = build(&panels, t, explode);
        Ok(Box3dScene {
            faces,
            center,
            radius: if radius == 0.0 || radius.is_nan() {
                1.0
            } else {
                radius
            },
        })
    }

    /// Flächen im Blick, von hinten nach vorne: je Fläche [Stirnseite 0/1, Licht 0 … 1, Zahl der Ringe,
    /// je Ring: Zahl der Punkte, dann x, y in CSS-Pixeln]. w, h: Größe der Fläche in CSS-Pixeln
    pub fn project(&self, yaw: f64, elev: f64, zoom: f64, w: f64, h: f64) -> Vec<f64> {
        let (cy, sy, ce, se) = (yaw.cos(), yaw.sin(), elev.cos(), elev.sin());
        let s = (w.min(h) / (2.15 * self.radius)) * zoom;
        let [mx, my, mz] = self.center;
        // erst um die Hochachse drehen, dann von schräg oben schauen: rechts, oben, Tiefe (größer = weiter weg)
        let view = |v: V3| -> V3 {
            let (x, y, z) = (v[0] - mx, v[1] - my, v[2] - mz);
            let (xr, yr) = (x * cy - y * sy, x * sy + y * cy);
            [xr, yr * se + z * ce, yr * ce - z * se]
        };
        let light = norm([-0.45, 0.75, -0.5]);
        let mut list: Vec<(&Face, Vec<Vec<V3>>, f64, f64)> = self
            .faces
            .iter()
            .map(|f| {
                let vp: Vec<Vec<V3>> = f
                    .pts
                    .iter()
                    .map(|r| r.iter().map(|q| view(*q)).collect())
                    .collect();
                let n = view([f.nrm[0] + mx, f.nrm[1] + my, f.nrm[2] + mz]);
                let (mut d, mut k) = (0.0, 0.0);
                for r in &vp {
                    for q in r {
                        d += q[2];
                        k += 1.0;
                    }
                }
                let shade = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).abs();
                (f, vp, d / k, shade)
            })
            .collect();
        // weiter weg zuerst; gleich weit: Reihenfolge bleibt (wie sort im Fenster)
        list.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        let mut out = vec![];
        for (f, vp, _, shade) in list {
            out.push(if f.edge { 1.0 } else { 0.0 });
            out.push(shade);
            out.push(vp.len() as f64);
            for r in vp {
                out.push(r.len() as f64);
                for q in r {
                    out.push(w / 2.0 + q[0] * s);
                    out.push(h / 2.0 - q[1] * s);
                }
            }
        }
        out
    }
}
