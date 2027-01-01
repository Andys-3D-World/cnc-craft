//! ENTWURF IN 3D IM PROBESTÜCK – wie das Rust-Fenster der App (src-ui/d3w.rs, vorher src/editor/design3d.ts):
//! Knopf „3D“ in der Zeichen-Leiste. Dieselbe Zeichnung, derselbe Editor – nur schräg betrachtet. Die Maus wird auf die
//! Material-Oberseite (Z = 0) gerechnet: View::to_world/to_screen (view2d.rs) gehen bei eingeschaltetem 3D über die Kamera
//! hier, deshalb arbeiten alle Werkzeuge weiter (zeichnen, auswählen, verschieben, Griffe, Fang, Maße). Die Linien der
//! Zeichnung malt die Grafikkarte schräg (Matrix wie matrix() der App), Auswahl und Vorschau malen die Werkzeuge selbst.
//! Darunter: Bett mit Raster, Material (eingetragenes Rohteil, sonst rund um die Zeichnung) und beim Fräsen Wände jeder
//! Form bis zu ihrer Frästiefe (durchsichtig, Farbe des Fräs-Modus, Auswahl grün), Sperrzonen rot bis zu ihrer Höhe.
//! Maus wie die App: links = Editor, rechts ziehen oder Hand = drehen, Mitte, Shift + rechts oder Hand + Leertaste/Shift =
//! verschieben, Rad = Zoom zum Mauszeiger. Ansicht oben / 3D / vorn, Tiefen-Griff unter der Auswahl (nur Fräse).
//! Kamera und 2D-Ansicht bleiben gleich (gleich viele Punkte je mm in der Mitte): „Alles zeigen“ ändert auch die Kamera,
//! beim Ausschalten kommt die alte 2D-Ansicht wieder.
//!
//! Anders als in der App: ohne das gerechnete Fräsergebnis aus dem G-Code und ohne 3D-Körper (beides zeigt das Fenster
//! „3D-Ansicht“, view3dwin.rs), ohne Spannbacken und Werkzeugreihe; gemalt mit egui (Wände und Material nach Abstand
//! sortiert statt Tiefenpuffer). Nur Anzeige und Bearbeitung der Formen – an die Maschine geht von hier nichts.
use crate::project::{self, MM_TO_PX};
use crate::settings::Settings;
use crate::view2d::{paint_deep, Deep, View};
use crate::{theme, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use serde_json::Value;
use std::cell::Cell;
use std::f64::consts::{FRAC_PI_2, PI};
use std::time::{Duration, Instant};

const MM: f64 = MM_TO_PX;
const FOV: f64 = 0.6;
const MIN_EL: f64 = 0.14;
const MAX_EL: f64 = FRAC_PI_2;
/// mehr Wände zeichnet der Entwurf nicht (MAX_POINTS der App)
const MAX_POINTS: usize = 150_000;
/// Rohteil, Drehachse und Material neu lesen (wie stockview.rs)
const RELOAD: Duration = Duration::from_millis(1500);
/// Tiefen-Griff (.design3d-depth)
const DEPTH_GREEN: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);

fn t2() -> f64 {
    (FOV / 2.0).tan()
}

// ------------------------------------------------------------------ Rechnung (wie d3w.rs, vorher design3dMath.ts)

/// Kamera schaut auf einen Punkt der Material-Oberseite (Z = 0): Abstand, Drehung (yaw) und Höhe über der Ebene (el).
/// Welt in mm wie im G-Code: x rechts, y nach hinten, z nach oben. Bildschirm in Punkten ab links oben.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub tx: f64,
    pub ty: f64,
    pub dist: f64,
    pub yaw: f64,
    pub el: f64,
}

/// Größe der Fläche
#[derive(Clone, Copy, Debug)]
pub struct Vw {
    pub w: f64,
    pub h: f64,
}

pub fn clamp_cam(c: Cam) -> Cam {
    Cam { dist: c.dist.clamp(2.0, 50000.0), el: c.el.clamp(MIN_EL, MAX_EL), ..c }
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
    let (c, s) = (a.cos(), a.sin());
    let mut m = ident();
    m[5] = c as f32;
    m[6] = s as f32;
    m[9] = -s as f32;
    m[10] = c as f32;
    m
}
fn rot_z(a: f64) -> M4 {
    let (c, s) = (a.cos(), a.sin());
    let mut m = ident();
    m[0] = c as f32;
    m[1] = s as f32;
    m[4] = -s as f32;
    m[5] = c as f32;
    m
}
/// Welt (mm) → Bildschirm-Matrix (Spalten hintereinander, wie WebGL); size = Größe der Szene, damit nichts abgeschnitten wird
pub fn matrix(c: Cam, v: Vw, size: f64) -> M4 {
    let view = mul(&trans(0.0, 0.0, -c.dist), &mul(&rot_x(-(PI / 2.0 - c.el)), &mul(&rot_z(c.yaw), &trans(-c.tx, -c.ty, 0.0))));
    let near = (c.dist * 0.02).max(0.5);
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
/// Matrix als vier Spalten (für den Shader in view2d.rs)
fn columns(m: &M4) -> [[f32; 4]; 4] {
    [[m[0], m[1], m[2], m[3]], [m[4], m[5], m[6], m[7]], [m[8], m[9], m[10], m[11]], [m[12], m[13], m[14], m[15]]]
}

/// Welt → Kamera (x rechts, y oben, z zum Betrachter; sichtbar ist z < 0)
pub fn cam_space(c: Cam, p: [f64; 3]) -> [f64; 3] {
    let (cy, sy, dx, dy) = (c.yaw.cos(), c.yaw.sin(), p[0] - c.tx, p[1] - c.ty);
    let (rx, ry) = (dx * cy - dy * sy, dx * sy + dy * cy);
    let a = PI / 2.0 - c.el;
    let (ca, sa) = (a.cos(), a.sin());
    [rx, ry * ca + p[2] * sa, -ry * sa + p[2] * ca - c.dist]
}
/// Kamera-Punkt (z < 0) → Bildschirm
fn to_px(v: Vw, q: [f64; 3]) -> (f64, f64) {
    let k = v.h / 2.0 / t2() / -q[2];
    (v.w / 2.0 + q[0] * k, v.h / 2.0 - q[1] * k)
}

/// Punkt der Welt auf den Bildschirm. None = hinter der Kamera
pub fn project(c: Cam, v: Vw, x: f64, y: f64, z: f64) -> Option<(f64, f64)> {
    let q = cam_space(c, [x, y, z]);
    (q[2] <= -1e-6).then(|| to_px(v, q))
}

/// Wo trifft der Sehstrahl durch diesen Bildschirm-Punkt die Ebene Z = z? None = gar nicht (über dem Horizont)
pub fn on_plane(c: Cam, v: Vw, px: f64, py: f64, z: f64) -> Option<(f64, f64)> {
    let k = t2() / (v.h / 2.0);
    let (dx, dy, dz) = ((px - v.w / 2.0) * k, -(py - v.h / 2.0) * k, -1.0);
    let a = PI / 2.0 - c.el;
    let (ca, sa) = (a.cos(), a.sin());
    // zurück in die Welt: erst Neigung, dann Drehung
    let back = |x: f64, y: f64, zz: f64| {
        let (ry, rz) = (y * ca - zz * sa, y * sa + zz * ca);
        let (cy, sy) = (c.yaw.cos(), c.yaw.sin());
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

/// Lage der Kamera in der Welt (für Vorder-/Rückseiten des Materials)
pub fn eye(c: Cam) -> [f64; 3] {
    let (ce, se) = (c.el.cos(), c.el.sin());
    [c.tx - c.dist * ce * c.yaw.sin(), c.ty - c.dist * ce * c.yaw.cos(), c.dist * se]
}

/// Bildschirm-Punkte je mm in der Mitte des Bildes
pub fn px_per_mm(c: Cam, v: Vw) -> f64 {
    v.h / 2.0 / t2() / c.dist
}
pub fn dist_for(pxmm: f64, v: Vw) -> f64 {
    v.h / 2.0 / t2() / pxmm
}

/// Zum Punkt p (auf der Ebene) hin zoomen: p bleibt unter der Maus
pub fn zoom_at(c: Cam, p: Option<(f64, f64)>, factor: f64) -> Cam {
    let n = clamp_cam(Cam { dist: c.dist * factor, ..c });
    let k = n.dist / c.dist;
    match p {
        None => n,
        Some((px, py)) => Cam { tx: px + (c.tx - px) * k, ty: py + (c.ty - py) * k, ..n },
    }
}

/// Verschieben: die Ebene folgt der Maus (der Punkt unter `a` liegt danach unter `b`)
pub fn pan_by(c: Cam, v: Vw, a: (f64, f64), b: (f64, f64)) -> Cam {
    match (on_plane(c, v, a.0, a.1, 0.0), on_plane(c, v, b.0, b.1, 0.0)) {
        (Some(p), Some(q)) => Cam { tx: c.tx + p.0 - q.0, ty: c.ty + p.1 - q.1, ..c },
        _ => c,
    }
}

/// Drehen und Neigen mit der Maus (0,008 je Punkt wie die App)
pub fn orbit(c: Cam, dx: f64, dy: f64) -> Cam {
    clamp_cam(Cam { yaw: c.yaw + dx * 0.008, el: c.el + dy * 0.008, ..c })
}

/// Tiefe ziehen: neue Tiefe (negativ) aus der Mausbewegung nach unten. Je flacher der Blick, desto direkter
pub fn drag_depth(c: Cam, v: Vw, z0: f64, dy_px: f64, max: f64, step: f64) -> f64 {
    let z = z0 - dy_px / (px_per_mm(c, v) * c.el.cos().max(0.25));
    // Math.round
    let r = ((z.clamp(-max, 0.0) / step) + 0.5).floor() * step;
    if r.abs() < 1e-9 {
        0.0
    } else {
        format!("{r:.3}").parse().unwrap_or(r)
    }
}

/// Mausbewegung auf der Ebene (mm) zwischen zwei Bildschirm-Punkten – so viel wandert eine gezogene Form (im Betrieb
/// rechnet das der Editor selbst über to_world; hier für den Test)
#[cfg(test)]
pub fn plane_delta(c: Cam, v: Vw, a: (f64, f64), b: (f64, f64)) -> Option<(f64, f64)> {
    let p = on_plane(c, v, a.0, a.1, 0.0)?;
    let q = on_plane(c, v, b.0, b.1, 0.0)?;
    Some((q.0 - p.0, q.1 - p.1))
}

/// Vieleck (Kamera-Punkte) an der nahen Ebene z = −near abschneiden (Sutherland–Hodgman)
pub fn clip_poly(pts: &[[f64; 3]], near: f64) -> Vec<[f64; 3]> {
    let inside = |p: &[f64; 3]| p[2] <= -near;
    let cut = |a: &[f64; 3], b: &[f64; 3]| {
        let t = (-near - a[2]) / (b[2] - a[2]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, -near]
    };
    let mut out = Vec::with_capacity(pts.len() + 2);
    for i in 0..pts.len() {
        let (a, b) = (&pts[i], &pts[(i + 1) % pts.len()]);
        match (inside(a), inside(b)) {
            (true, true) => out.push(*b),
            (true, false) => out.push(cut(a, b)),
            (false, true) => {
                out.push(cut(a, b));
                out.push(*b);
            }
            (false, false) => {}
        }
    }
    out
}
/// Strecke (Kamera-Punkte) an der nahen Ebene abschneiden
pub fn clip_seg(a: [f64; 3], b: [f64; 3], near: f64) -> Option<([f64; 3], [f64; 3])> {
    let (ia, ib) = (a[2] <= -near, b[2] <= -near);
    if !ia && !ib {
        return None;
    }
    let cut = |p: &[f64; 3], q: &[f64; 3]| {
        let t = (-near - p[2]) / (q[2] - p[2]);
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, -near]
    };
    Some(match (ia, ib) {
        (true, true) => (a, b),
        (true, false) => (a, cut(&a, &b)),
        _ => (cut(&a, &b), b),
    })
}
fn near_of(c: Cam) -> f64 {
    (c.dist * 0.02).max(0.5)
}

fn vw(r: Rect) -> Vw {
    Vw { w: (r.width() as f64).max(1.0), h: (r.height() as f64).max(1.0) }
}

// ------------------------------------------------------------------ Zustand

/// Eine Wand: Pfade der Form (mm), unten z, oben zt
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub paths: Vec<(Vec<[f64; 2]>, bool)>,
    pub z: f64,
    pub zt: f64,
    pub rgb: [u8; 3],
    pub ko: bool,
    /// Bohren / offene Form: senkrechter Strich in der Mitte bis zur Tiefe
    pub drill: Option<[f64; 2]>,
}

/// Was unter der Zeichnung steht (App-Seite rechnet es bei Änderungen neu, design3d::ui malt es)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub bed: [f64; 2],
    /// Dicke des Materials
    pub t: f64,
    /// Fläche des Materials x0, y0, x1, y1 (mm)
    pub block: Option<[f64; 4]>,
    pub block_rgb: [u8; 3],
    pub block_alpha: f32,
    pub walls: Vec<Wall>,
}

struct DepthDrag {
    y0: f32,
    z0: f64,
    before: Vec<Value>,
}

pub struct D3 {
    pub cam: Cam,
    /// 2D-Ansicht vor dem Einschalten (kommt beim Ausschalten wieder)
    saved2d: (f32, Vec2),
    /// zuletzt in die 2D-Ansicht geschrieben (hat sie jemand anders geändert, z. B. „Alles zeigen“: Kamera daraus)
    wrote: (f32, Vec2),
    /// letzter Punkt auf der Ebene (Maus über dem Horizont)
    last_far: Cell<Option<(f64, f64)>>,
    /// Maus: 0 = nichts, 1 = drehen, 2 = verschieben
    pub drag: u8,
    pub scene: Scene,
    /// dieselben Wände, fertig zum Malen
    sides: Sides,
    /// Netz der Wände zu dieser Kamera und Fläche: bleibt, solange sich nichts bewegt
    mesh: std::cell::RefCell<Option<(Cam, Rect, std::sync::Arc<egui::Mesh>)>>,
    /// woraus die Szene gebaut ist
    key: u64,
    from: From3,
    at: Option<Instant>,
    depth: Option<DepthDrag>,
}
/// Was nicht in der Zeichnung steht: Rohteil, Farbe des Materials, Werkzeugreihe
type From3 = (Option<crate::stockplate::Plate>, [u8; 3], Vec<Wall>);

/// Eine Wand zwischen zwei Punkten (mm) von `z` bis `zt`
#[derive(Clone, Copy, Debug, PartialEq)]
struct Side {
    a: [f64; 2],
    b: [f64; 2],
    z: f64,
    zt: f64,
    rgb: [u8; 3],
    alpha: f32,
}
#[derive(Clone, Debug, Default)]
struct Sides {
    /// im Material (bis zur Oberseite) und darüber hinaus (Sperrzonen)
    under: Vec<Side>,
    above: Vec<Side>,
    /// Kanten am Grund, dazu die senkrechten Striche der Bohrungen
    deep: std::sync::Arc<Vec<Deep>>,
    version: u64,
}
impl Sides {
    fn of(s: &Scene) -> Sides {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let (mut under, mut above, mut deep) = (Vec::new(), Vec::new(), Vec::new());
        let at = |q: [f64; 2], z: f64| [q[0] as f32, q[1] as f32, z as f32];
        let mut points = 0usize;
        'walls: for w in &s.walls {
            let alpha = if w.ko { 0.3 } else { 0.28 };
            let c = rgba(w.rgb, 0.95).to_srgba_unmultiplied();
            for (pts, closed) in &w.paths {
                points += pts.len();
                if points > MAX_POINTS {
                    break 'walls;
                }
                let n = if *closed { pts.len() } else { pts.len().saturating_sub(1) };
                for i in 0..n {
                    let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                    under.push(Side { a, b, z: w.z, zt: w.zt.min(0.0), rgb: w.rgb, alpha });
                    deep.push(Deep { a: at(a, w.z), b: at(b, w.z), rgba: c });
                    // Sperrzone über die Oberseite hinaus
                    if w.zt > 0.0 {
                        above.push(Side { a, b, z: 0.0, zt: w.zt, rgb: w.rgb, alpha });
                    }
                }
            }
            if let Some(q) = w.drill {
                deep.push(Deep { a: at(q, 0.0), b: at(q, w.z), rgba: c });
            }
        }
        Sides { under, above, deep: std::sync::Arc::new(deep), version: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }
    }
}

impl D3 {
    fn new(scale: f32, off: Vec2) -> D3 {
        D3 {
            cam: Cam { tx: 150.0, ty: 150.0, dist: 500.0, yaw: -0.45, el: 0.75 },
            saved2d: (scale, off),
            wrote: (f32::NAN, Vec2::splat(f32::NAN)),
            last_far: Cell::new(None),
            drag: 0,
            scene: Scene::default(),
            sides: Sides::default(),
            mesh: Default::default(),
            key: 0,
            from: Default::default(),
            at: None,
            depth: None,
        }
    }

    /// Welt (mm) → Bildschirm; hinter der Kamera: ganz nah davor gerechnet (weit draußen)
    pub fn screen(&self, r: Rect, x: f64, y: f64, z: f64) -> Pos2 {
        let q = cam_space(self.cam, [x, y, z]);
        let (sx, sy) = to_px(vw(r), [q[0], q[1], q[2].min(-1e-3)]);
        pos2(r.min.x + sx as f32, r.min.y + sy as f32)
    }

    /// Bildschirm → Punkt auf der Oberseite (mm); über dem Horizont der letzte gültige
    pub fn plane(&self, r: Rect, p: Pos2) -> (f64, f64) {
        match on_plane(self.cam, vw(r), (p.x - r.min.x) as f64, (p.y - r.min.y) as f64, 0.0) {
            Some(w) => {
                self.last_far.set(Some(w));
                w
            }
            None => self.last_far.get().unwrap_or((self.cam.tx, self.cam.ty)),
        }
    }
}

// ------------------------------------------------------------------ Kamera ↔ Ansicht der Zeichenfläche

/// 2D-Ansicht → Kamera (beim Einschalten und wenn z. B. „Alles zeigen“ den Zoom geändert hat)
fn from2d(view: &mut View, r: Rect) {
    let v = vw(r);
    let bed_h = view.bed[1] as f64;
    let (scale, ox, oy) = (view.scale as f64, view.off.x as f64, view.off.y as f64);
    let Some(d) = view.d3.as_mut() else { return };
    let x = (v.w / 2.0 - ox) / scale / MM;
    let y = (bed_h - (v.h / 2.0 - oy) / scale) / MM;
    d.cam = clamp_cam(Cam { tx: x, ty: y, dist: dist_for(scale * MM, v), ..d.cam });
    to2d(view, r);
}
/// Kamera → 2D-Ansicht: gleich viele Punkte je mm, gleiche Mitte. So passen Griffe, Fang und Klick-Abstände
fn to2d(view: &mut View, r: Rect) {
    let v = vw(r);
    let bed_h = view.bed[1] as f64;
    let Some(d) = view.d3.as_mut() else { return };
    let c = d.cam;
    let scale = px_per_mm(c, v) / MM;
    let off = vec2((v.w / 2.0 - c.tx * MM * scale) as f32, (v.h / 2.0 - (bed_h - c.ty * MM) * scale) as f32);
    d.wrote = (scale as f32, off);
    view.scale = scale as f32;
    view.off = off;
}
fn set_cam(view: &mut View, r: Rect, c: Cam) {
    if let Some(d) = view.d3.as_mut() {
        d.cam = clamp_cam(c);
    }
    to2d(view, r);
}

// ------------------------------------------------------------------ Fläche: Maus und Bild

/// Zeichenfläche im 3D-Entwurf (statt View::ui). `pan` = Hand-Werkzeug oder Leertaste
pub fn ui(view: &mut View, ui: &mut egui::Ui, pan: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    view.rect = r;
    if view.fit {
        view.fit_to(r);
        view.fit = false;
        from2d(view, r);
    } else if view.d3.as_ref().is_some_and(|d| d.wrote != (view.scale, view.off)) {
        from2d(view, r);
    }
    let v = vw(r);
    let typing = ui.ctx().egui_wants_keyboard_input();
    let (mods, space, down) = ui.input(|i| (i.modifiers, !typing && i.key_down(Key::Space), i.pointer.any_down()));
    let Some(d) = view.d3.as_mut() else { return resp };
    let mut cam = d.cam;
    // rechts/Hand = drehen, Mitte, Shift + rechts, Hand + Leertaste/Shift = verschieben, links = Editor
    if resp.drag_started() {
        d.drag = if resp.drag_started_by(egui::PointerButton::Middle) {
            2
        } else if resp.drag_started_by(egui::PointerButton::Secondary) {
            if mods.shift { 2 } else { 1 }
        } else if resp.drag_started_by(egui::PointerButton::Primary) && pan {
            if space || mods.shift { 2 } else { 1 }
        } else {
            0
        };
    }
    if d.drag != 0 && resp.dragged() {
        let dl = resp.drag_delta();
        if d.drag == 2 {
            if let Some(pos) = resp.interact_pointer_pos() {
                let (b, a) = (pos - r.min, pos - dl - r.min);
                cam = pan_by(cam, v, (a.x as f64, a.y as f64), (b.x as f64, b.y as f64));
            }
        } else {
            cam = orbit(cam, dl.x as f64, dl.y as f64);
        }
    }
    if resp.drag_stopped() || !down {
        d.drag = 0;
    }
    if let Some(h) = resp.hover_pos() {
        let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
        let f = if zoom != 1.0 {
            1.0 / zoom as f64
        } else if scroll.y != 0.0 {
            (-scroll.y as f64 * 0.0025).exp()
        } else {
            1.0
        };
        if f != 1.0 {
            let p = on_plane(cam, v, (h.x - r.min.x) as f64, (h.y - r.min.y) as f64, 0.0);
            cam = zoom_at(cam, p, f);
        }
    }
    if cam != d.cam {
        set_cam(view, r, cam);
    }
    let cur = resp.hover_pos().map(|h| view.to_world(r, h));
    view.cursor_mm = cur.map(|w| [(w[0] / MM) as f32, (w[1] / MM) as f32]);
    if d_drag(view) != 0 {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }

    let p = ui.painter_at(r);
    p.rect_filled(r, 5, theme::CANVAS_BG);
    let Some(d) = view.d3.as_ref() else { return resp };
    let cam = d.cam;
    paint_scene(&p, r, d);
    let ppp = ui.ctx().pixels_per_point();
    view.paint_under(&p, r, ppp);
    let size = d.scene.bed[0].max(d.scene.bed[1]);
    view.paint_lines(&p, r, ppp, Some(columns(&matrix(cam, v, size))));
    view.paint_zone_lines(&p, r);
    // Nullpunkt-Marke auf der Oberseite
    if let Some(o) = project(cam, v, 0.0, 0.0, 0.0).map(|q| r.min + vec2(q.0 as f32, q.1 as f32)).filter(|o| r.contains(*o)) {
        let st = Stroke::new(1.2, theme::LABEL);
        p.circle_filled(o, 2.5, theme::LABEL);
        for (a, b) in [((1.0, 0.0), (-1.0, 0.0)), ((0.0, 1.0), (0.0, -1.0))] {
            let q = |e: (f64, f64)| project(cam, v, e.0 * 8.0 / px_per_mm(cam, v).max(1e-6), e.1 * 8.0 / px_per_mm(cam, v).max(1e-6), 0.0);
            if let (Some(a), Some(b)) = (q(a), q(b)) {
                p.line_segment([r.min + vec2(a.0 as f32, a.1 as f32), r.min + vec2(b.0 as f32, b.1 as f32)], st);
            }
        }
    }
    resp
}
fn d_drag(view: &View) -> u8 {
    view.d3.as_ref().map_or(0, |d| d.drag)
}

fn rgba(c: [u8; 3], a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}
fn shade(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (v as f32 * k).round().clamp(0.0, 255.0) as u8)
}

/// Vielecke und Linien in Kamera-Punkten (abgeschnitten) → Bildschirm
struct Painter3<'a> {
    p: &'a egui::Painter,
    r: Rect,
    c: Cam,
    v: Vw,
    near: f64,
}
impl Painter3<'_> {
    fn scr(&self, q: [f64; 3]) -> Pos2 {
        let (x, y) = to_px(self.v, q);
        self.r.min + vec2(x as f32, y as f32)
    }
    /// konvexes Vieleck (Welt) in ein Netz, Fächer aus Dreiecken
    fn poly(&self, m: &mut egui::Mesh, pts: &[[f64; 3]], col: Color32) {
        let cs: Vec<[f64; 3]> = pts.iter().map(|q| cam_space(self.c, *q)).collect();
        let cl = clip_poly(&cs, self.near);
        if cl.len() < 3 {
            return;
        }
        let i0 = m.vertices.len() as u32;
        for q in &cl {
            m.colored_vertex(self.scr(*q), col);
        }
        for k in 1..cl.len() as u32 - 1 {
            m.add_triangle(i0, i0 + k, i0 + k + 1);
        }
    }
    fn line(&self, a: [f64; 3], b: [f64; 3], st: Stroke) {
        if let Some((a, b)) = clip_seg(cam_space(self.c, a), cam_space(self.c, b), self.near) {
            self.p.line_segment([self.scr(a), self.scr(b)], st);
        }
    }
    /// Wände von hinten nach vorn in ein Netz
    fn sides(&self, list: &[Side]) -> egui::Mesh {
        let e = eye(self.c);
        // Lage und Richtungen der Kamera einmal, danach nur noch zusammenzählen
        let o = cam_space(self.c, [0.0; 3]);
        let way = |q: [f64; 3]| {
            let p = cam_space(self.c, q);
            [p[0] - o[0], p[1] - o[1], p[2] - o[2]]
        };
        let (ux, uy, uz) = (way([1.0, 0.0, 0.0]), way([0.0, 1.0, 0.0]), way([0.0, 0.0, 1.0]));
        let cam = |q: [f64; 2], z: f64| [0, 1, 2].map(|i| o[i] + q[0] * ux[i] + q[1] * uy[i] + z * uz[i]);
        // (Tiefe, Ecken auf dem Bildschirm, Farbe): kleinere Tiefe = weiter weg
        let mut quads: Vec<([Pos2; 4], Color32)> = Vec::with_capacity(list.len());
        let mut order: Vec<(f64, u32)> = Vec::with_capacity(list.len());
        for s in list {
            let q = [cam(s.a, s.z), cam(s.b, s.z), cam(s.b, s.zt), cam(s.a, s.zt)];
            let depth = (q[0][2] + q[1][2] + q[2][2] + q[3][2]) / 4.0;
            let mut add = |p: [Pos2; 4]| {
                // ganz neben der Fläche: nicht zu sehen
                let out = |f: &dyn Fn(&Pos2) -> bool| p.iter().all(f);
                if out(&|p| p.x < self.r.min.x) || out(&|p| p.x > self.r.max.x) || out(&|p| p.y < self.r.min.y) || out(&|p| p.y > self.r.max.y) {
                    return;
                }
                // etwas Licht: Wände quer zum Blick heller
                let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
                let l = dx.hypot(dy).max(1e-9);
                let (nx, ny) = (dy / l, -dx / l);
                let (ex, ey) = (e[0] - (s.a[0] + s.b[0]) / 2.0, e[1] - (s.a[1] + s.b[1]) / 2.0);
                let k = 0.7 + 0.3 * ((nx * ex + ny * ey) / ex.hypot(ey).max(1e-9)).abs() as f32;
                order.push((depth, quads.len() as u32));
                quads.push((p, rgba(shade(s.rgb, k), s.alpha)));
            };
            if q.iter().all(|p| p[2] <= -self.near) {
                add(q.map(|p| self.scr(p)));
            } else {
                // reicht hinter die Kamera: abschneiden, der Rest sind drei bis fünf Ecken
                let c: Vec<Pos2> = clip_poly(&q, self.near).iter().map(|p| self.scr(*p)).collect();
                if c.len() >= 3 {
                    add([c[0], c[1], c[2], *c.get(3).unwrap_or(&c[2])]);
                }
                if c.len() > 4 {
                    add([c[0], c[3], c[4], c[4]]);
                }
            }
        }
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut m = egui::Mesh::default();
        m.vertices.reserve(order.len() * 4);
        m.indices.reserve(order.len() * 6);
        for (_, i) in order {
            let (p, col) = quads[i as usize];
            let i0 = m.vertices.len() as u32;
            p.iter().for_each(|q| m.colored_vertex(*q, col));
            m.indices.extend_from_slice(&[i0, i0 + 1, i0 + 2, i0, i0 + 2, i0 + 3]);
        }
        m
    }
}

/// Bett, Wände, Material und Sperrzonen (unter der Zeichnung). Ohne Tiefenpuffer: Bett zuerst, dann die Wände im Material
/// (von hinten nach vorn), dann die sichtbaren Seiten des Materials, zuletzt was über die Oberseite ragt (Sperrzonen)
fn paint_scene(p: &egui::Painter, r: Rect, d: &D3) {
    let (c, s) = (d.cam, &d.scene);
    let pp = Painter3 { p, r, c, v: vw(r), near: near_of(c) };
    let t = s.t;
    let (bw, bh) = (s.bed[0], s.bed[1]);
    // Bett: Platte, Raster, roter Rand (wie build_bed)
    let z = -t - 0.05;
    let mut m = egui::Mesh::default();
    pp.poly(&mut m, &[[0.0, 0.0, z - 0.05], [bw, 0.0, z - 0.05], [bw, bh, z - 0.05], [0.0, bh, z - 0.05]], Color32::from_rgb(26, 26, 31));
    p.add(egui::Shape::mesh(m));
    let big = bw.max(bh);
    let step = if big > 2500.0 {
        100.0
    } else if big > 800.0 {
        50.0
    } else {
        10.0
    };
    let gst = Stroke::new(1.0, Color32::from_rgb(51, 51, 64));
    let mut x = step;
    while x < bw {
        pp.line([x, 0.0, z], [x, bh, z], gst);
        x += step;
    }
    let mut y = step;
    while y < bh {
        pp.line([0.0, y, z], [bw, y, z], gst);
        y += step;
    }
    let est = Stroke::new(1.5, Color32::from_rgb(255, 77, 77));
    for (a, b) in [([0.0, 0.0], [bw, 0.0]), ([bw, 0.0], [bw, bh]), ([bw, bh], [0.0, bh]), ([0.0, bh], [0.0, 0.0])] {
        pp.line([a[0], a[1], z], [b[0], b[1], z], est);
    }
    // Wände im Material (bis zur Oberseite), von hinten nach vorn
    let e = eye(c);
    let mut known = d.mesh.borrow_mut();
    let walls = match &*known {
        Some((kc, kr, m)) if (*kc, *kr) == (c, r) => m.clone(),
        _ => {
            let m = std::sync::Arc::new(pp.sides(&d.sides.under));
            *known = Some((c, r, m.clone()));
            m
        }
    };
    p.add(egui::Shape::Mesh(walls));
    paint_deep(p, r, &d.sides.deep, d.sides.version);
    // Material: nur die Seiten, die zur Kamera zeigen
    if let Some([x0, y0, x1, y1]) = s.block {
        let (z0, z1) = (-t, -0.02);
        let faces: [([f64; 3], [[f64; 3]; 4], f32); 5] = [
            ([0.0, -1.0, 0.0], [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]], 0.82),
            ([0.0, 1.0, 0.0], [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], 0.82),
            ([-1.0, 0.0, 0.0], [[x0, y0, z0], [x0, y1, z0], [x0, y1, z1], [x0, y0, z1]], 0.68),
            ([1.0, 0.0, 0.0], [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]], 0.68),
            ([0.0, 0.0, 1.0], [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], 1.0),
        ];
        let mut m = egui::Mesh::default();
        for (n, q, k) in faces {
            let to_eye = [e[0] - q[0][0], e[1] - q[0][1], e[2] - q[0][2]];
            if n[0] * to_eye[0] + n[1] * to_eye[1] + n[2] * to_eye[2] > 0.0 {
                pp.poly(&mut m, &q, rgba(shade(s.block_rgb, k), s.block_alpha));
            }
        }
        p.add(egui::Shape::mesh(m));
        // Kanten der Oberseite
        let est = Stroke::new(1.0, rgba(shade(s.block_rgb, 0.55), 0.9));
        for (a, b) in [([x0, y0], [x1, y0]), ([x1, y0], [x1, y1]), ([x1, y1], [x0, y1]), ([x0, y1], [x0, y0])] {
            pp.line([a[0], a[1], z1], [b[0], b[1], z1], est);
        }
    }
    if !d.sides.above.is_empty() {
        p.add(egui::Shape::mesh(pp.sides(&d.sides.above)));
        for w in &d.sides.above {
            pp.line([w.a[0], w.a[1], w.zt], [w.b[0], w.b[1], w.zt], Stroke::new(1.2, rgba(w.rgb, 0.95)));
        }
    }
}

// ------------------------------------------------------------------ App: Ein/Aus, Szene, Leiste, Tiefen-Griff

/// Material-Farbe (Grundfarbe aus mattable.rs; gewählt im Fenster „3D-Ansicht“, sonst Birke)
fn block_rgb(st: &Settings) -> [u8; 3] {
    let id = st.get(crate::view3dwin::KEY).and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("material").and_then(Value::as_str).map(String::from)).unwrap_or_else(|| "birch".into());
    crate::view3dwin::mat_of(&id).base.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

/// Dicke: eingetragen, sonst Laser 3, Plasma 2, sonst die tiefste Frästiefe (mindestens 6)
pub fn thickness(mode: &str, plate_thick: f64, shapes: &[&Value]) -> f64 {
    if plate_thick > 0.0 {
        return plate_thick;
    }
    match mode {
        "laser" => 3.0,
        "plasma" => 2.0,
        _ => shapes.iter().filter(|s| !project::is_keep_out(s)).fold(6.0, |m, s| m.max(depth_of(s).abs())),
    }
}
fn depth_of(s: &Value) -> f64 {
    // der Laser schneidet hier nichts aus
    if crate::laserstep::flag(s) {
        return 0.0;
    }
    let n = crate::jobtext::js_number(s.get("millingDepth"));
    if n.is_finite() { n } else { 0.0 }
}

/// Szene aus den gezeigten Formen (Stellen im Bett wie ed.sel)
pub fn build_scene(mode: &str, bed: [f64; 2], shapes: &[Value], sel: &std::collections::BTreeSet<usize>, plate: Option<&crate::stockplate::Plate>, rgb: [u8; 3]) -> Scene {
    let shown: Vec<&Value> = shapes.iter().filter(|s| !project::not_shown(s)).collect();
    let t = thickness(mode, plate.map_or(0.0, |p| if p.thick.is_finite() { p.thick } else { 0.0 }), &shown);
    let mill = mode == "mill";
    let block = match plate.filter(|p| p.own && p.w > 0.0 && p.h > 0.0) {
        Some(p) => Some([p.x, p.y, p.x + p.w, p.y + p.h]),
        None => {
            let parts: Vec<Value> = shown.iter().filter(|s| !project::is_keep_out(s)).map(|s| (*s).clone()).collect();
            crate::shapes::group_bounds(&parts).map(|b| [b.min_x / MM - 12.0, b.min_y / MM - 12.0, b.max_x / MM + 12.0, b.max_y / MM + 12.0])
        }
    };
    let mut walls = Vec::new();
    for (i, s) in shapes.iter().enumerate() {
        if project::not_shown(s) || s.get("type").and_then(Value::as_str) == Some("image") {
            continue;
        }
        let ko = project::is_keep_out(s);
        // Laser/Plasma/Plotter: die Wände lägen ganz im undurchsichtigen Material (in der App verdeckt)
        if !ko && !mill {
            continue;
        }
        let on = sel.contains(&i);
        let k = s.get("keepOut");
        let zt = if ko { crate::keepout::keep_values(k.and_then(|k| k.get("height")), k.and_then(|k| k.get("margin"))).0 } else { 0.0 };
        let z = if ko { -t } else { depth_of(s).min(0.0) };
        let mode_s = s.get("millingMode").and_then(Value::as_str).unwrap_or("");
        let rgb = if ko {
            [0xff, 0x4d, 0x4d]
        } else if on {
            [0x34, 0xd1, 0x7b]
        } else {
            let c = if crate::laserstep::flag(s) { crate::laserstep::COLOR } else { project::mode_color(mode_s) };
            [c[0], c[1], c[2]]
        };
        let ps = crate::shapes::shape_to_paths(s);
        let closed = !ps.is_empty() && ps.iter().all(|p| p.closed);
        let paths: Vec<(Vec<[f64; 2]>, bool)> = ps.iter().map(|p| (p.pts.iter().filter(|q| q.x.is_finite() && q.y.is_finite()).map(|q| [q.x / MM, q.y / MM]).collect(), p.closed)).collect();
        let drill = (!closed || mode_s == "drill").then(|| crate::shapes::shape_bounds(s).map(|b| [(b.min_x + b.max_x) / 2.0 / MM, (b.min_y + b.max_y) / 2.0 / MM])).flatten();
        walls.push(Wall { paths, z, zt, rgb, ko, drill });
    }
    Scene { bed, t, block, block_rgb: if mode == "plasma" { [140, 145, 153] } else { rgb }, block_alpha: if mill { 0.55 } else { 1.0 }, walls }
}

/// Wann geht der 3D-Entwurf nicht: Drehbank oder Drehachse (außer Plasma) – can_show der App
pub fn can_show(mode: &str, rotary_on: bool) -> bool {
    mode != "lathe" && !(rotary_on && mode != "plasma")
}

impl App {
    pub(crate) fn d3_on(&self) -> bool {
        self.view.d3.is_some()
    }

    fn d3_allowed(&self) -> bool {
        let mode = self.project.machine_mode(self.project.active).to_string();
        can_show(&mode, crate::gcodesteps::Rotary::load(&Settings::load()).on)
    }

    /// Knopf „3D“
    pub(crate) fn d3_toggle(&mut self) {
        if self.d3_on() {
            self.d3_close();
            return;
        }
        if !self.d3_allowed() {
            self.log(self.tx.t("d3.notHere"));
            return;
        }
        // Kamera aus der 2D-Ansicht beim nächsten Bild (wrote ist noch leer)
        self.view.d3 = Some(Box::new(D3::new(self.view.scale, self.view.off)));
    }

    pub(crate) fn d3_close(&mut self) {
        let Some(d) = self.view.d3.take() else { return };
        if let Some(dd) = d.depth {
            self.ed.record_since(&mut self.project, dd.before);
        }
        self.view.scale = d.saved2d.0;
        self.view.off = d.saved2d.1;
    }

    /// vor dem Malen: Szene neu, wenn sich etwas geändert hat (und alle 1,5 s Rohteil/Drehachse/Material lesen)
    pub(crate) fn d3_frame(&mut self) {
        if !self.d3_on() {
            return;
        }
        let mode = self.project.machine_mode(self.project.active).to_string();
        if mode == "lathe" {
            self.d3_close();
            return;
        }
        let Some(d) = self.view.d3.as_ref() else { return };
        let stale = d.at.is_none_or(|a| a.elapsed() >= RELOAD);
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (self.view.version(), self.project.active, &self.ed.sel, &mode).hash(&mut h);
            h.finish()
        };
        if !stale && key == d.key {
            return;
        }
        let st = Settings::load();
        if stale && !can_show(&mode, crate::gcodesteps::Rotary::load(&st).on) {
            self.d3_close();
            return;
        }
        let plate = if matches!(mode.as_str(), "mill" | "laser" | "plasma") { crate::stockplate::Plate::load(&st, &mode, self.project.active, self.project.bed) } else { None };
        let from = (plate, block_rgb(&st), self.rack_walls(0.0));
        if stale && key == d.key && from == d.from {
            // nur nachgesehen, nichts hat sich geändert
            if let Some(d) = self.view.d3.as_mut() {
                d.at = Some(Instant::now());
            }
            return;
        }
        let mut scene = build_scene(&mode, self.project.bed, self.project.shapes(), &self.ed.sel, from.0.as_ref(), from.1);
        scene.walls.extend(self.rack_walls(scene.t));
        if let Some(d) = self.view.d3.as_mut() {
            d.sides = Sides::of(&scene);
            d.mesh.take();
            d.scene = scene;
            d.key = key;
            d.from = from;
            if stale {
                d.at = Some(Instant::now());
            }
        }
    }

    /// Formen für den Tiefen-Griff: Auswahl ohne Sperrzonen und Bilder, nur Fräse
    fn d3_depth_shapes(&self) -> Vec<usize> {
        if self.project.bed_mode(self.project.active) != "mill" {
            return vec![];
        }
        let shapes = self.project.shapes();
        self.ed.sel.iter().copied().filter(|&i| shapes.get(i).is_some_and(|s| !project::is_keep_out(s) && !crate::laserstep::flag(s) && s.get("type").and_then(Value::as_str) != Some("image"))).collect()
    }

    /// nach View::ui: Leiste (oben / 3D / vorn), Hinweis und Tiefen-Griff. true = die Maus gehört gerade dem 3D
    /// (drehen, verschieben, Tiefe ziehen) – dann bekommt der Editor sie nicht
    pub(crate) fn d3_overlay(&mut self, ui: &mut egui::Ui, vr: Rect) -> bool {
        let Some(d) = self.view.d3.as_ref() else { return false };
        let cam = d.cam;
        let v = vw(vr);
        let p = ui.painter_at(vr);
        // Leiste oben rechts (.design3d-bar)
        let f = theme::font(10.6, theme::W::Regular);
        let labels = [("top", self.tx.t("sim.viewTop")), ("3d", "3D".to_string()), ("front", self.tx.t("sim.viewFront"))];
        let ws: Vec<f32> = labels.iter().map(|l| crate::shell::text_w(ui, &l.1, f.clone()) + 16.0).collect();
        let bar_w = ws.iter().sum::<f32>() + 6.0 * (ws.len() as f32 - 1.0) + 16.0;
        let bar = Rect::from_min_size(pos2(vr.max.x - 10.0 - bar_w, vr.min.y + 10.0), vec2(bar_w, 32.0));
        p.rect_filled(bar, 6, theme::BG_PANEL.gamma_multiply(0.82));
        let mut x = bar.min.x + 8.0;
        let mut pick = None;
        for ((k, l), w) in labels.iter().zip(&ws) {
            let br = Rect::from_min_size(pos2(x, bar.min.y + 5.0), vec2(*w, 22.0));
            x += w + 6.0;
            let resp = ui.interact(br, ui.scope_id().with(("d3v", *k)), Sense::click());
            p.rect_filled(br, 5, if resp.hovered() { theme::BG_PANEL2.gamma_multiply(1.4) } else { theme::BG_PANEL2 });
            p.rect_stroke(br, 5, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
            p.text(br.center(), Align2::CENTER_CENTER, l, f.clone(), theme::TEXT);
            if resp.clicked() {
                pick = Some(*k);
            }
        }
        if let Some(k) = pick {
            let yaw = if k == "3d" { -0.45 } else { 0.0 };
            let el = match k {
                "top" => MAX_EL,
                "front" => 0.2,
                _ => 0.75,
            };
            set_cam(&mut self.view, vr, Cam { yaw, el, ..cam });
        }
        // Würfel zum Drehen unter der Leiste (viewcube.rs): seine Neigung zählt von oben
        let turning = self.view.d3.as_ref().is_some_and(|d| d.drag != 0);
        let now = (cam.yaw as f32, (PI / 2.0 - cam.el) as f32);
        let range = ((PI / 2.0 - MAX_EL) as f32, (PI / 2.0 - MIN_EL) as f32);
        if let Some((yaw, tilt)) = crate::viewcube::show(ui, vr, pos2(bar.max.x, bar.max.y + 6.0), now, range, turning) {
            set_cam(&mut self.view, vr, Cam { yaw: yaw as f64, el: PI / 2.0 - tilt as f64, ..cam });
            ui.ctx().request_repaint();
        }
        // Hinweis unten links (.design3d-hint)
        let hint = self.tx.t("d3.hint");
        p.text(pos2(vr.min.x + 10.0, vr.max.y - 8.0), Align2::LEFT_BOTTOM, hint, theme::font(9.8, theme::W::Regular), theme::MUTED);

        // Tiefen-Griff an der Unterkante der Auswahl (nur Fräse, nicht von ganz oben)
        let ds = self.d3_depth_shapes();
        let shapes = self.project.shapes();
        let first_depth = ds.first().and_then(|&i| shapes.get(i)).map(depth_of).unwrap_or(0.0);
        let sel_vals: Vec<Value> = ds.iter().filter_map(|&i| shapes.get(i).cloned()).collect();
        let dragging = self.view.d3.as_ref().is_some_and(|d| d.depth.is_some());
        let at = crate::shapes::group_bounds(&sel_vals)
            .filter(|_| cam.el < 1.4 || dragging)
            .and_then(|b| project(cam, v, (b.min_x + b.max_x) / 2.0 / MM, (b.min_y + b.max_y) / 2.0 / MM, first_depth));
        let mut busy = self.view.d3.as_ref().is_some_and(|d| d.drag != 0);
        if let Some((hx, hy)) = at {
            let text = format!("↑↓ {}", crate::curvetools::fmt_len_u(-first_depth));
            let hf = theme::font(10.4, theme::W::Regular);
            let tw = crate::shell::text_w(ui, &text, hf.clone());
            let hr = Rect::from_center_size(vr.min + vec2(hx as f32, hy as f32 + 6.0 + 11.0), vec2(tw + 18.0, 22.0));
            let resp = ui.interact(hr, ui.scope_id().with("d3depth"), Sense::drag()).on_hover_text(self.tx.t("d3.depthTip"));
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            p.rect_filled(hr, 11, Color32::from_rgba_unmultiplied(16, 40, 28, 235));
            p.rect_stroke(hr, 11, Stroke::new(1.0, DEPTH_GREEN), StrokeKind::Inside);
            p.text(hr.center(), Align2::CENTER_CENTER, text, hf, Color32::from_rgb(0xd7, 0xff, 0xe8));
            if resp.drag_started() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let before = self.project.shapes().to_vec();
                    if let Some(d) = self.view.d3.as_mut() {
                        d.depth = Some(DepthDrag { y0: pos.y, z0: first_depth, before });
                    }
                }
            }
            let fine = ui.input(|i| i.modifiers.shift);
            if let (true, Some(pos)) = (resp.dragged(), resp.interact_pointer_pos()) {
                if let Some((y0, z0)) = self.view.d3.as_ref().and_then(|d| d.depth.as_ref()).map(|dd| (dd.y0, dd.z0)) {
                    let z = drag_depth(cam, v, z0, (pos.y - y0) as f64, 300.0, if fine { 0.01 } else { 0.1 });
                    let shapes = self.project.shapes_mut();
                    let mut changed = false;
                    for &i in &ds {
                        if let Some(o) = shapes.get_mut(i).and_then(Value::as_object_mut) {
                            if o.get("millingDepth").and_then(Value::as_f64) != Some(z) {
                                o.insert("millingDepth".into(), serde_json::json!(z));
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        self.refresh(false);
                    }
                }
            }
            if resp.drag_stopped() {
                if let Some(dd) = self.view.d3.as_mut().and_then(|d| d.depth.take()) {
                    self.ed.record_since(&mut self.project, dd.before);
                }
            }
            busy |= resp.hovered() || resp.dragged() || resp.drag_stopped();
        }
        busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: Vw = Vw { w: 800.0, h: 600.0 };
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

    // ---- wie die Tests in d3w.rs (vorher tests/design3d.test.ts)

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
            // Spalten für den Shader: Spalte k = m[k*4 ..]
            assert_eq!(columns(&m)[3][1], m[13]);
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
        let k = px_per_mm(c, V) * c.el.cos();
        near(drag_depth(c, V, -2.0, 3.0 * k, 300.0, 0.1), -5.0, 0.051);
        assert_eq!(drag_depth(c, V, -2.0, -50.0 * k, 300.0, 0.1), 0.0);
        assert_eq!(drag_depth(c, V, -2.0, 1e6, 300.0, 0.1), -300.0);
        assert!(drag_depth(cams()[0], V, -2.0, 10.0, 300.0, 0.1).is_finite());
    }

    // ---- nur im Probestück

    #[test]
    fn eye_sits_where_the_rays_come_from() {
        for c in cams() {
            let e = eye(c);
            // vom Auge aus liegt die Mitte genau in Blickrichtung (Kamera-x/y = 0) und im Abstand dist
            let q = cam_space(c, [c.tx, c.ty, 0.0]);
            near(q[0], 0.0, 1e-9);
            near(q[1], 0.0, 1e-9);
            near(q[2], -c.dist, 1e-9);
            near(((e[0] - c.tx).powi(2) + (e[1] - c.ty).powi(2) + e[2].powi(2)).sqrt(), c.dist, 1e-6);
            let ce = cam_space(c, e);
            near(ce[0].abs() + ce[1].abs() + ce[2].abs(), 0.0, 1e-6);
        }
    }

    #[test]
    fn dragging_a_shape_follows_the_mouse_on_the_plane() {
        // Form liegt unter a; nach dem Ziehen um plane_delta(a, b) liegt sie unter b – egal wie schräg
        for c in cams() {
            let (a, b) = ((380.0, 330.0), (452.0, 281.0));
            let p = on_plane(c, V, a.0, a.1, 0.0).unwrap();
            let (dx, dy) = plane_delta(c, V, a, b).unwrap();
            let q = project(c, V, p.0 + dx, p.1 + dy, 0.0).unwrap();
            near(q.0, b.0, 1e-6);
            near(q.1, b.1, 1e-6);
        }
        // von oben ist es einfach der Maßstab (Bildschirm-y nach unten = Welt-y nach unten)
        let c = cams()[0];
        let k = px_per_mm(c, V);
        let (dx, dy) = plane_delta(c, V, (400.0, 300.0), (400.0 + 10.0 * k, 300.0 + 5.0 * k)).unwrap();
        near(dx, 10.0, 1e-9);
        near(dy, -5.0, 1e-9);
    }

    #[test]
    fn panning_keeps_the_grabbed_point_under_the_mouse() {
        for c in cams() {
            let (a, b) = ((300.0, 350.0), (420.0, 310.0));
            let p = on_plane(c, V, a.0, a.1, 0.0).unwrap();
            let n = pan_by(c, V, a, b);
            let q = project(n, V, p.0, p.1, 0.0).unwrap();
            near(q.0, b.0, 1e-6);
            near(q.1, b.1, 1e-6);
            assert_eq!((n.dist, n.yaw, n.el), (c.dist, c.yaw, c.el));
        }
        // Drehen bleibt in den Grenzen
        assert_eq!(orbit(cams()[0], 0.0, 1000.0).el, MAX_EL);
        near(orbit(cams()[1], 10.0, 0.0).yaw, cams()[1].yaw + 0.08, 1e-12);
    }

    #[test]
    fn clipping_at_the_near_plane() {
        // ganz davor: unverändert; ganz dahinter: leer; halb: Schnittpunkte auf z = −near
        let sq = |z0: f64, z1: f64| vec![[0.0, 0.0, z0], [1.0, 0.0, z0], [1.0, 1.0, z1], [0.0, 1.0, z1]];
        assert_eq!(clip_poly(&sq(-5.0, -5.0), 1.0).len(), 4);
        assert!(clip_poly(&sq(5.0, 5.0), 1.0).is_empty());
        let h = clip_poly(&sq(-3.0, 1.0), 1.0);
        assert_eq!(h.len(), 4);
        assert!(h.iter().all(|p| p[2] <= -1.0 + 1e-12));
        assert!(h.iter().any(|p| (p[2] + 1.0).abs() < 1e-12 && (p[1] - 0.5).abs() < 1e-12));
        assert_eq!(clip_seg([0.0, 0.0, 2.0], [0.0, 0.0, 3.0], 1.0), None);
        let (a, b) = clip_seg([0.0, 0.0, -3.0], [4.0, 0.0, 1.0], 1.0).unwrap();
        assert_eq!(a, [0.0, 0.0, -3.0]);
        near(b[0], 2.0, 1e-12);
        near(b[2], -1.0, 1e-12);
    }

    fn view_on(r: Rect) -> View {
        let mut v = View::new();
        v.set(&[], [300.0, 200.0], true);
        v.fit_to(r);
        v.d3 = Some(Box::new(D3::new(v.scale, v.off)));
        from2d(&mut v, r);
        v
    }

    #[test]
    fn camera_and_2d_view_agree_and_switching_back_restores_2d() {
        let r = Rect::from_min_size(pos2(30.0, 50.0), vec2(800.0, 600.0));
        let mut plain = View::new();
        plain.set(&[], [300.0, 200.0], true);
        plain.fit_to(r);
        let v = view_on(r);
        let c = v.d3.as_ref().unwrap().cam;
        // gleiche Mitte, gleich viele Punkte je mm wie die 2D-Ansicht
        let mid = plain.to_world(r, r.center());
        near(c.tx, mid[0] / MM, 1e-2);
        near(c.ty, mid[1] / MM, 1e-2);
        near(px_per_mm(c, vw(r)), plain.scale as f64 * MM, 1e-4);
        // to2d schreibt dieselbe Ansicht zurück (nur Rundung von f32)
        assert!((v.scale - plain.scale).abs() < 1e-4 && (v.off - plain.off).length() < 1e-2);
        // Ausschalten: die alte 2D-Ansicht kommt wieder
        assert_eq!(v.d3.as_ref().unwrap().saved2d, (plain.scale, plain.off));
    }

    #[test]
    fn picking_in_3d_goes_through_the_plane() {
        // to_world/to_screen der Zeichenfläche laufen schräg über die Kamera: hin und zurück derselbe Punkt
        let r = Rect::from_min_size(pos2(30.0, 50.0), vec2(800.0, 600.0));
        let mut v = view_on(r);
        let c = Cam { yaw: -0.45, el: 0.75, ..v.d3.as_ref().unwrap().cam };
        set_cam(&mut v, r, c);
        for (x, y) in [(100.0f32, 80.0f32), (250.0, 150.0), (420.0, 330.0)] {
            let s = v.to_screen(r, x, y);
            let w = v.to_world(r, s);
            near(w[0], x as f64, 1e-2);
            near(w[1], y as f64, 1e-2);
        }
        // eine Form in der Mitte des Bildes wird dort gefunden (edit::hit arbeitet in Welt-Pixeln)
        let mut p = crate::project::Project::empty();
        let mut seed = 7u64;
        let at = v.to_world(r, r.center());
        p.shapes_mut().push(crate::edit::circle(&mut seed, at[0], at[1], 20.0));
        let hit = v.to_world(r, v.to_screen(r, (at[0] + 20.0) as f32, at[1] as f32));
        assert_eq!(crate::edit::hit(&p, hit[0], hit[1], 6.0 / v.scale as f64), Some(0));
        // über dem Horizont: der letzte gültige Punkt
        set_cam(&mut v, r, Cam { el: MIN_EL, ..c });
        let ok = v.to_world(r, r.center());
        assert_eq!(v.to_world(r, pos2(r.center().x, r.min.y)), ok);
    }

    #[test]
    fn scene_walls_depth_and_colors() {
        let sq = |id: &str, mode: &str, depth: f64| serde_json::json!({ "id": id, "type": "rect", "x": 20, "y": 20, "w": 40, "h": 40, "millingMode": mode, "millingDepth": depth });
        let mut ko = sq("k", "outside", -1.0);
        ko["keepOut"] = serde_json::json!({ "height": 25 });
        let shapes = vec![sq("a", "pocket", -4.0), sq("b", "outside", -12.0), ko];
        let sel: std::collections::BTreeSet<usize> = [1].into();
        let s = build_scene("mill", [300.0, 200.0], &shapes, &sel, None, [200, 180, 140]);
        // Dicke = tiefste Frästiefe (mindestens 6), Material rund um die Zeichnung + 12 mm
        assert_eq!(s.t, 12.0);
        assert_eq!(s.block, Some([10.0 - 12.0, 10.0 - 12.0, 30.0 + 12.0, 30.0 + 12.0]));
        assert_eq!(s.walls.len(), 3);
        assert_eq!((s.walls[0].z, s.walls[0].rgb), (-4.0, [0xff, 0x4d, 0x4d]));
        assert_eq!((s.walls[1].z, s.walls[1].rgb), (-12.0, [0x34, 0xd1, 0x7b]));
        assert_eq!((s.walls[2].z, s.walls[2].zt, s.walls[2].ko), (-12.0, 25.0, true));
        assert_eq!(s.block_alpha, 0.55);
        // Laser: nur die Sperrzone (der Rest läge im undurchsichtigen Material), Dicke 3
        let l = build_scene("laser", [300.0, 200.0], &shapes, &sel, None, [200, 180, 140]);
        assert_eq!((l.t, l.walls.len(), l.block_alpha), (3.0, 1, 1.0));
        assert!(can_show("mill", false) && can_show("plasma", true) && !can_show("laser", true) && !can_show("lathe", false));
    }

    /// so wie die Wände früher gemalt wurden: jede Ecke einzeln auf den Bildschirm, hinter der Kamera abgeschnitten
    fn plain(pp: &Painter3, list: &[Side]) -> Vec<(f64, Vec<Pos2>)> {
        let mut out: Vec<(f64, Vec<Pos2>)> = list
            .iter()
            .map(|s| {
                let q = [[s.a[0], s.a[1], s.z], [s.b[0], s.b[1], s.z], [s.b[0], s.b[1], s.zt], [s.a[0], s.a[1], s.zt]].map(|p| cam_space(pp.c, p));
                (q.iter().map(|p| p[2]).sum::<f64>() / 4.0, clip_poly(&q, pp.near).iter().map(|p| pp.scr(*p)).collect())
            })
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    #[test]
    fn walls_look_the_same_as_drawn_one_by_one() {
        let ctx = egui::Context::default();
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(V.w as f32, V.h as f32));
        let p = egui::Painter::new(ctx, egui::LayerId::background(), r);
        let shapes = vec![
            serde_json::json!({"id":"a","type":"circle","x":300,"y":200,"w":80,"h":80,"millingMode":"pocket","millingDepth":-6}),
            serde_json::json!({"id":"b","type":"rect","x":20,"y":20,"w":400,"h":300,"millingMode":"outside","millingDepth":-12}),
            serde_json::json!({"id":"c","type":"rect","x":450,"y":100,"w":60,"h":60,"keepOut":true}),
        ];
        let scene = build_scene("mill", [300.0, 200.0], &shapes, &Default::default(), None, [200, 180, 140]);
        let sides = Sides::of(&scene);
        assert!(sides.under.len() > 20 && sides.deep.len() >= sides.under.len());
        let area = |q: &[Pos2]| (0..q.len()).map(|i| { let (a, b) = (q[i], q[(i + 1) % q.len()]); (a.x * b.y - b.x * a.y) as f64 }).sum::<f64>().abs() / 2.0;
        let seen = |q: &[Pos2]| {
            let b = Rect::from_points(q);
            q.len() >= 3 && !(b.max.x < r.min.x || b.min.x > r.max.x || b.max.y < r.min.y || b.min.y > r.max.y)
        };
        // dazu eine Kamera mitten in den Wänden: ein Teil liegt hinter ihr
        for c in cams().into_iter().chain([Cam { tx: 150.0, ty: 60.0, dist: 40.0, yaw: 0.4, el: 0.3 }]) {
            let pp = Painter3 { p: &p, r, c, v: V, near: near_of(c) };
            let m = pp.sides(&sides.under);
            assert!(m.is_valid());
            let old: Vec<(f64, Vec<Pos2>)> = plain(&pp, &sides.under).into_iter().filter(|q| seen(&q.1)).collect();
            let sum: f64 = old.iter().map(|q| area(&q.1)).sum();
            let now: f64 = m.indices.chunks(3).map(|t| area(&[0, 1, 2].map(|k| m.vertices[t[k] as usize].pos))).sum();
            near(now / sum.max(1.0), sum / sum.max(1.0), 1e-3);
            if old.iter().all(|q| q.1.len() == 4) {
                // dieselben Vierecke, von hinten nach vorn (gleich weit weg: egal, welches zuerst). clip_poly fängt bei der
                // zweiten Ecke an: welche die erste ist, zählt nicht
                let same = |o: &[Pos2], q: &[egui::epaint::Vertex]| (0..4).any(|k| (0..4).all(|i| (o[(i + k) % 4] - q[i].pos).length() < 0.02));
                assert_eq!(m.vertices.len(), old.len() * 4);
                let mut left: Vec<_> = old.iter().collect();
                let mut last = f64::NEG_INFINITY;
                for q in m.vertices.chunks(4) {
                    let k = left.iter().position(|o| same(&o.1, q)).expect("unknown wall");
                    let o = left.remove(k);
                    assert!(o.0 > last - 1e-6, "{} after {last}", o.0);
                    last = o.0;
                }
            }
        }
    }
}
