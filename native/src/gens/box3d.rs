//! 3D-ANSICHT DER KISTEN, DES VOGELHAUSES UND DER FORMBOX wie src-ui/box3d.rs + box3dv.rs der App: aus den Platten
//! (Lage in der fertigen Kiste: `at`, gebogene Wand: `wrap`) werden Flächen (oben, unten, jede Stirnseite); „Auseinander“
//! schiebt jede Platte von der Kistenmitte weg. Je Bild werden die Flächen in den Blick gedreht, ihr Licht gerechnet
//! und von hinten nach vorne gemalt (Holz hell, Stirnseiten dunkler). Ziehen = drehen, Rad = zoomen, Doppelklick =
//! zurück – wie im Fenster der App. Nur Anzeige; die Rechnung ist Zeile für Zeile die der App.
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use serde::Deserialize;
use serde_json::Value;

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
    /// gravierte Symbole (stamp.rs)
    #[serde(default)]
    marks: Vec<Vec<P>>,
    #[serde(default)]
    at: Option<Place>,
    #[serde(default)]
    wrap: Option<Wrap>,
    /// nur "faces" (Ober- und Unterseite) oder nur "edges" (Stirnseiten) – Steckmodelle malen ihre Flächen in Feldern
    #[serde(default)]
    only: Option<String>,
    /// Bezugspunkt fürs Auseinanderziehen statt der Mitte der Punkte (alle Felder einer Platte gehen gemeinsam)
    #[serde(default)]
    pivot: Option<P>,
}

struct Face {
    pts: Vec<Vec<V3>>,
    /// Gravur auf dieser Fläche
    marks: Vec<Vec<V3>>,
    nrm: V3,
    edge: bool,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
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

/// Punkt der Platte in der Kiste: Ecke + u·x + v·y + n·s
fn world(a: &Place, x: f64, y: f64, s: f64) -> V3 {
    [0, 1, 2].map(|k| a.o[k] + a.u[k] * x + a.v[k] * y + a.n[k] * s)
}

/// Flächen aller Platten; Mitte und Größe aus den nicht verschobenen Punkten (build in box3d.rs der App)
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
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let size = len(sub(hi, lo)) / 2.0;

    let mut faces = vec![];
    for p in panels {
        if let Some(w) = &p.wrap {
            // gebogene Wand: nur die Fläche (ohne Biegeschnitte)
            let n = w.ring.len();
            for i in 0..n {
                let (a, b) = (&w.ring[i], &w.ring[(i + 1) % n]);
                faces.push(Face { pts: vec![vec![[a.x, a.y, w.z0], [b.x, b.y, w.z0], [b.x, b.y, w.z1], [a.x, a.y, w.z1]]], marks: vec![], nrm: norm([b.y - a.y, a.x - b.x, 0.0]), edge: false });
            }
            continue;
        }
        let Some(at) = &p.at else { continue };
        if p.pts.is_empty() {
            continue;
        }
        // Verschiebung beim Auseinanderziehen: von der Kistenmitte zur Plattenmitte
        let n = p.pts.len() as f64;
        let (cx, cy) = match &p.pivot {
            Some(q) => (q.x, q.y),
            None => (p.pts.iter().fold(0.0, |s, q| s + q.x) / n, p.pts.iter().fold(0.0, |s, q| s + q.y) / n),
        };
        let dir = sub(world(at, cx, cy, t / 2.0), center);
        let dl = len(dir);
        let dl = if dl == 0.0 || dl.is_nan() { 1.0 } else { dl };
        let off = if explode > 0.0 { dir.map(|v| (v / dl) * explode * size * 0.6) } else { [0.0; 3] };
        let w = |x: f64, y: f64, s: f64| {
            let v = world(at, x, y, s);
            [v[0] + off[0], v[1] + off[1], v[2] + off[2]]
        };
        let mut rings: Vec<&Vec<P>> = vec![&p.pts];
        if let Some(h) = &p.holes {
            rings.extend(h.iter());
        }
        // die Gravur liegt außen: auf der Seite weiter weg von der Kistenmitte, dort von außen lesbar
        let up = cross(at.u, at.v);
        let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let far = dot(dir, at.n) >= 0.0;
        let turned = dot(up, at.n) * if far { 1.0 } else { -1.0 } < 0.0;
        let (lo, hi) = p.pts.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q.x), h.max(q.x)));
        // umdrehen geht nur bei einer Platte, die links und rechts gleich ist – sonst käme die Gravur nach innen
        let same = rings.iter().flat_map(|r| r.iter()).all(|q| rings.iter().flat_map(|r| r.iter()).any(|r| (lo + hi - q.x - r.x).abs() < 0.05 && (q.y - r.y).abs() < 0.05));
        let (outside, turned) = if turned && !same { (!far, false) } else { (far, turned) };
        let (faces_too, edges_too) = match p.only.as_deref() {
            Some("faces") => (true, false),
            Some("edges") => (false, true),
            _ => (true, true),
        };
        for s in [0.0, t].into_iter().filter(|_| faces_too) {
            let mine = (s > 0.0) == outside;
            let marks = p.marks.iter().filter(|_| mine).map(|r| r.iter().map(|q| w(if turned { lo + hi - q.x } else { q.x }, q.y, s)).collect()).collect();
            faces.push(Face { marks, pts: rings.iter().map(|r| r.iter().map(|q| w(q.x, q.y, s)).collect()).collect(), nrm: at.n, edge: false });
        }
        // Kanten (Stirnseiten) jeder Kontur
        for r in rings.iter().filter(|_| edges_too) {
            let m = r.len();
            for i in 0..m {
                let (a, b) = (&r[i], &r[(i + 1) % m]);
                let (a0, b0) = (w(a.x, a.y, 0.0), w(b.x, b.y, 0.0));
                let (b1, a1) = (w(b.x, b.y, t), w(a.x, a.y, t));
                faces.push(Face { marks: vec![], pts: vec![vec![a0, b0, b1, a1]], nrm: norm(cross(sub(b0, a0), at.n)), edge: true });
            }
        }
    }
    (faces, center, size * (1.0 + explode * 0.6))
}

/// fertige Flächen einer Kiste (Box3dScene der App)
pub struct Scene3 {
    faces: Vec<Face>,
    center: V3,
    radius: f64,
}

/// eine Fläche im Blick: Stirnseite?, Licht 0 … 1, Ringe in Pixeln (von der Mitte der Fläche aus)
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub edge: bool,
    pub shade: f64,
    pub rings: Vec<Vec<[f64; 2]>>,
    pub marks: Vec<Vec<[f64; 2]>>,
}

impl Scene3 {
    /// Platten als JSON-Liste (pts, holes, at, wrap wie boxgen.rs), Dicke t, Auseinander 0 … 1
    pub fn new(panels: &Value, t: f64, explode: f64) -> Scene3 {
        let ps: Vec<Panel> = serde_json::from_value(panels.clone()).unwrap_or_default();
        let (faces, center, radius) = build(&ps, t, explode);
        Scene3 { faces, center, radius: if radius == 0.0 || radius.is_nan() { 1.0 } else { radius } }
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Flächen im Blick, von hinten nach vorne (project in box3d.rs der App); w, h: Größe der Fläche in Pixeln
    pub fn project(&self, yaw: f64, elev: f64, zoom: f64, w: f64, h: f64) -> Vec<Shown> {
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
                let vp: Vec<Vec<V3>> = f.pts.iter().map(|r| r.iter().map(|q| view(*q)).collect()).collect();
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
        // weiter weg zuerst; gleich weit: Reihenfolge bleibt (stabil wie sort im Fenster)
        list.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        let px = |r: Vec<V3>| -> Vec<[f64; 2]> { r.into_iter().map(|q| [w / 2.0 + q[0] * s, h / 2.0 - q[1] * s]).collect() };
        list.into_iter()
            .map(|(f, vp, _, shade)| Shown { edge: f.edge, shade, rings: vp.into_iter().map(px).collect(), marks: f.marks.iter().map(|r| px(r.iter().map(|q| view(*q)).collect())).collect() })
            .collect()
    }
}

/// `hsl(h, s%, l%)` → Farbe (CSS-Regel)
fn hsl(h: f64, s: f64, l: f64, a: u8) -> Color32 {
    let (s, l) = (s / 100.0, l / 100.0);
    let k = |n: f64| (n + h / 30.0) % 12.0;
    let q = s * l.min(1.0 - l);
    let f = |n: f64| l - q * (-1.0f64).max((k(n) - 3.0).min((9.0 - k(n)).min(1.0)));
    let c = |v: f64| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(c(f(0.0)), c(f(8.0)), c(f(4.0)), a)
}
/// Holz: Flächen hell, Stirnseiten (Kanten) dunkler wie gelaserte Schnittkanten (fill_of in box3dv.rs)
pub fn fill_of(edge: bool, shade: f64) -> Color32 {
    let l = if edge { 22.0 + 22.0 * shade } else { 42.0 + 30.0 * shade };
    hsl(30.0, if edge { 40.0 } else { 48.0 }, l, 255)
}

/// Blick auf die Kiste (wie im Fenster der App: yaw −0,6, Höhe 0,55, Zoom 1)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub yaw: f64,
    pub elev: f64,
    pub zoom: f64,
}
impl Default for Cam {
    fn default() -> Self {
        Cam { yaw: -0.6, elev: 0.55, zoom: 1.0 }
    }
}
impl Cam {
    /// ziehen = drehen, Rad = zoomen, Doppelklick = zurück (Ereignisse der Leinwand in box3dv.rs)
    pub fn input(&mut self, resp: &egui::Response, ui: &egui::Ui) {
        if resp.dragged() {
            let d = resp.drag_delta();
            self.yaw -= d.x as f64 * 0.01;
            self.elev = (self.elev + d.y as f64 * 0.01).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        }
        if resp.hovered() {
            // je Rad-Ereignis ein Schritt (wie das wheel-Ereignis im Fenster); nach oben = näher
            let steps: Vec<f32> = ui.input(|i| i.raw.events.iter().filter_map(|e| if let egui::Event::MouseWheel { delta, .. } = e { Some(delta.y) } else { None }).filter(|d| *d != 0.0).collect());
            for dy in steps {
                let k = if dy > 0.0 { 1.15 } else { 1.0 / 1.15 };
                self.zoom = (self.zoom * k).clamp(0.3, 6.0);
            }
        }
        if resp.double_clicked() {
            *self = Cam::default();
        }
    }
}

/// höchstens so viele Ecken je Bild (etwa 40 MB)
const MAX_VERTICES: usize = 2_000_000;

/// Kiste in das Rechteck malen
pub fn paint(p: &egui::Painter, rect: Rect, sc: &Scene3, cam: Cam) {
    let (w, h) = (rect.width().max(10.0) as f64, rect.height().max(10.0) as f64);
    let to = |q: [f64; 2]| Pos2::new(rect.min.x + q[0] as f32, rect.min.y + q[1] as f32);
    // Schutz: zu viele Ecken sprengen den Puffer der Grafikkarte (256 MB) und beenden das Programm – dann nur ein Teil
    let mut budget: usize = MAX_VERTICES;
    for f in sc.project(cam.yaw, cam.elev, cam.zoom, w, h) {
        let need = 3 * f.rings.iter().chain(&f.marks).map(Vec::len).sum::<usize>() + 4 * f.rings.iter().map(Vec::len).sum::<usize>();
        if need > budget {
            break;
        }
        budget -= need;
        let fill = fill_of(f.edge, f.shade);
        let mut m = egui::Mesh::default();
        for (list, color) in [(&f.rings, fill), (&f.marks, super::look::BURN)] {
            for t in super::look::even_odd(&list.iter().map(|r| r.as_slice()).collect::<Vec<_>>()) {
                let base = m.vertices.len() as u32;
                for q in t {
                    m.colored_vertex(to(q), color);
                }
                m.add_triangle(base, base + 1, base + 2);
            }
        }
        p.add(egui::Shape::mesh(m));
        let stroke = if f.edge { Stroke::new(0.6, fill) } else { Stroke::new(0.8, Color32::from_rgba_unmultiplied(40, 22, 8, 140)) };
        let mut lines = egui::Mesh::default();
        for r in &f.rings {
            if r.len() > 1 {
                let pts: Vec<Pos2> = r.iter().map(|q| to(*q)).collect();
                outline(&mut lines, &pts, stroke);
            }
        }
        p.add(egui::Shape::mesh(lines));
    }
}

/// Umriss als einzelne Striche (je Kante ein Viereck): eine geschlossene Linie mit Gehrung zieht an sehr spitzen Ecken
/// (schmale Schlitze, Platten fast von der Kante gesehen) lange Spitzen quer durchs Bild
fn outline(m: &mut egui::Mesh, pts: &[Pos2], s: Stroke) {
    let n = pts.len();
    let hw = s.width / 2.0;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let d = b - a;
        let l = d.length();
        if !(l > 1e-3) {
            continue;
        }
        let k = egui::vec2(-d.y, d.x) / l * hw;
        let base = m.vertices.len() as u32;
        for q in [a + k, b + k, b - k, a - k] {
            m.colored_vertex(q, s.color);
        }
        m.add_triangle(base, base + 1, base + 2);
        m.add_triangle(base, base + 2, base + 3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Würfel aus einer liegenden Platte: zwei Flächen + vier Stirnseiten, Licht und Lage wie die Rechnung der App
    #[test]
    fn one_plate_gives_top_bottom_and_four_edges() {
        let ps = json!([{ "pts": [{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }, { "x": 0, "y": 10 }],
            "at": { "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, 1, 0], "n": [0, 0, 1] } }]);
        let sc = Scene3::new(&ps, 2.0, 0.0);
        assert_eq!(sc.faces.len(), 6);
        assert_eq!(sc.center, [5.0, 5.0, 1.0]);
        // halbe Diagonale der Punkte auf halber Dicke (Höhe 0): √200 / 2
        assert!((sc.radius - 200f64.sqrt() / 2.0).abs() < 1e-12);
        let v = sc.project(0.0, 0.0, 1.0, 200.0, 100.0);
        assert_eq!(v.len(), 6);
        // von vorne (Höhe 0) ohne Drehung: Maßstab 100 / (2,15 · r)
        let s = 100.0 / (2.15 * sc.radius);
        let top = v.iter().find(|f| !f.edge && f.rings[0][0][1] < 50.0).unwrap();
        assert!((top.rings[0][0][0] - (100.0 - 5.0 * s)).abs() < 1e-9);
        // Auseinander schiebt nichts, wenn die Platte in der Mitte liegt, vergrößert aber den Blick
        let ex = Scene3::new(&ps, 2.0, 1.0);
        assert!((ex.radius - sc.radius * 1.6).abs() < 1e-12);
        // gebogene Wand: je Strecke eine Fläche, Normale nach außen
        let wr = json!([{ "wrap": { "loop": [{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }], "z0": 0, "z1": 5 } }]);
        let s2 = Scene3::new(&wr, 2.0, 0.0);
        assert_eq!(s2.faces.len(), 3);
        assert_eq!(s2.faces[0].nrm, [0.0, -1.0, 0.0]);
        assert!(Scene3::new(&json!([]), 2.0, 0.0).is_empty());
    }

    /// engraved symbols sit on one side only: outside, or inside when the plate cannot be turned around
    #[test]
    fn marks_go_to_the_side_they_end_up_on() {
        let side = |pts: Value, n: f64| {
            // two plates, so that the box has a middle between them
            let ps = json!([{ "pts": pts, "marks": [[{ "x": 1, "y": 1 }, { "x": 3, "y": 1 }, { "x": 3, "y": 3 }]], "at": { "o": [0, 0, 20], "u": [1, 0, 0], "v": [0, n, 0], "n": [0, 0, 1] } },
                { "pts": pts, "at": { "o": [0, 0, 0], "u": [1, 0, 0], "v": [0, n, 0], "n": [0, 0, 1] } }]);
            let sc = Scene3::new(&ps, 2.0, 0.0);
            let f: Vec<&Face> = sc.faces.iter().filter(|f| !f.marks.is_empty()).collect();
            assert_eq!(f.len(), 1);
            (f[0].marks[0][0][0], f[0].marks[0][0][2])
        };
        let even = json!([{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }, { "x": 0, "y": 10 }]);
        let odd = json!([{ "x": 0, "y": 0 }, { "x": 10, "y": 0 }, { "x": 10, "y": 10 }]);
        assert_eq!(side(even.clone(), 1.0), (1.0, 22.0));
        // drawn from the inside: turned over, mirrored, still on top
        assert_eq!(side(even, -1.0), (9.0, 22.0));
        assert_eq!(side(odd, -1.0), (1.0, 20.0));
    }

    #[test]
    fn wood_colours_like_css_hsl() {
        // hsl(30, 48%, 72%) und hsl(30, 40%, 22%)
        assert_eq!(fill_of(false, 1.0), Color32::from_rgb(218, 184, 149));
        assert_eq!(fill_of(true, 0.0), Color32::from_rgb(79, 56, 34));
    }
}
