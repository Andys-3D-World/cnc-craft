//! AUSWAHL MIT DER MAUS ANFASSEN WIE IN DER APP (Griffe aus src-ui/selst.rs, Ziehen aus src-ui/drawtools.rs: do_move,
//! do_scale, do_rotate, find_grab_point; Pfeiltasten aus src-ui/edcmd.rs: nudge).
//!
//! - 8 Griffe zum Skalieren (Ecken halten das Seitenverhältnis, Shift = frei, Strg/Alt = von der Mitte) und einer zum
//!   Drehen (Shift = 15°-Schritte), dazu Größe bzw. Winkel an der Maus.
//! - Verschieben auch aus dem Rahmen heraus, mit Fang an anderen Formen und am Raster; Shift oder Ortho = nur waagerecht
//!   oder senkrecht.
//! - Pfeiltasten schieben die Auswahl um 1 mm (Shift 10, Alt 0,1). Fährt die Tastatur gerade die Maschine (jogkeys.rs),
//!   bekommt die Zeichnung die Tasten nicht – eine Taste tut immer nur eines von beiden.
//!
//! Jede Aktion ist ein Rückgängig-Schritt (Editor::begin_move/end_move), auch mehrere Schübe mit gehaltener Pfeiltaste.
use crate::drawtools::snap_point;
use crate::edit::{self, Editor, Tool};
use crate::gcodesim::hypot2;
use crate::project::{Project, MM_TO_PX};
use crate::shapes::{self, Bounds};
use crate::shell::Drag;
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, CursorIcon, Key, Modifiers, Pos2, Rect, Response, Stroke, StrokeKind, Vec2};
use serde_json::Value;
use std::f64::consts::PI;

const HANDLE_HIT: f32 = 6.0;
const ROTATE_HIT: f32 = 9.0;
const ROTATE_OFFSET: f32 = 26.0;
const PAD: f32 = 10.0;
/// HANDLE_SIZE in src/editor/selection.ts
const HANDLE_SIZE: f32 = 8.0;
/// Fangradius beim Verschieben (wie SNAP_PX) und Umkreis für den Greifpunkt
const SNAP_PX: f64 = 10.0;
const GRAB_PX: f64 = 15.0;
/// kleinster Faktor beim Skalieren (MIN in do_scale)
const MIN: f64 = 0.001;
const SELECT: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);
const GRIP_FILL: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x26);

/// Name des Griffs wie in der App ("nw" … "w", "rotate")
pub type Grip = &'static str;

/// Was gerade gezogen wird (neben `Drag` in shell.rs)
#[derive(Default)]
pub struct GripState {
    /// Punkt der Auswahl, der beim Verschieben einrastet
    grab: [f64; 2],
    /// Auswahl-Rahmen vor dem Verschieben (für die Hilfslinien)
    start: Option<Bounds>,
    /// Rahmen der anderen Teile und die gleichen Abstände und Kanten, an denen die Auswahl gerade eingerastet ist (evenspace.rs)
    others: Vec<crate::evenspace::Frame>,
    pub even: crate::evenspace::Hit,
    /// Griff, Auswahl-Rahmen und gedrückter Punkt beim Anfang
    handle: Option<(Grip, Bounds, [f64; 2])>,
    /// Text an der Maus und Fangpunkt
    pub label: Option<String>,
    pub snap: Option<([f64; 2], &'static str)>,
    /// Pfeiltasten: Formen vor dem ersten Schub, das Bett dazu und die gehaltenen Tasten
    nudge: Option<(usize, Vec<Value>)>,
    keys: Vec<Key>,
}

// ------------------------------------------------------------------ Rechnung (ohne Fenster)

/// Lage der Griffe am Bildschirm (handles in selst.rs); tl/br = Ecken der Auswahl am Bildschirm
pub fn handles(tl: Pos2, br: Pos2) -> [(Grip, Pos2); 9] {
    let (x0, y0, x1, y1) = (tl.x - PAD, tl.y - PAD, br.x + PAD, br.y + PAD);
    let (xm, ym) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    [
        ("nw", pos2(x0, y0)),
        ("n", pos2(xm, y0)),
        ("ne", pos2(x1, y0)),
        ("e", pos2(x1, ym)),
        ("se", pos2(x1, y1)),
        ("s", pos2(xm, y1)),
        ("sw", pos2(x0, y1)),
        ("w", pos2(x0, ym)),
        ("rotate", pos2(xm, y0 - ROTATE_OFFSET)),
    ]
}

pub fn handle_at(hs: &[(Grip, Pos2)], p: Pos2) -> Option<Grip> {
    hs.iter()
        .find(|(n, h)| {
            let r = if *n == "rotate" { ROTATE_HIT } else { HANDLE_HIT };
            (p.x - h.x).abs() <= r && (p.y - h.y).abs() <= r
        })
        .map(|(n, _)| *n)
}

fn center(b: &Bounds) -> [f64; 2] {
    [(b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0]
}

/// Festpunkt und Faktoren (do_scale): shift = Ecken ohne festes Seitenverhältnis, mid = von der Mitte aus
pub fn scale_by(name: &str, b: &Bounds, cur: [f64; 2], shift: bool, mid: bool) -> ([f64; 2], f64, f64) {
    let [cx, cy] = center(b);
    let has = |c: char| name.contains(c);
    let hp = [if has('w') { b.min_x } else if has('e') { b.max_x } else { cx }, if has('s') { b.min_y } else if has('n') { b.max_y } else { cy }];
    let anchor = if mid {
        [cx, cy]
    } else {
        [if has('w') { b.max_x } else if has('e') { b.min_x } else { cx }, if has('s') { b.max_y } else if has('n') { b.min_y } else { cy }]
    };
    let ([ax, ay], [px, py]) = (anchor, cur);
    let (hx, hy) = (hp[0] - ax, hp[1] - ay);
    let part = |h: f64, d: f64| if h != 0.0 { d / h } else { 1.0 };
    let (mut sx, mut sy) = (1.0, 1.0);
    if name.len() == 2 {
        if shift {
            sx = part(hx, px - ax);
            sy = part(hy, py - ay);
        } else {
            // Seitenverhältnis bleibt: Projektion der Maus auf die Diagonale
            let len2 = hx * hx + hy * hy;
            let s = if len2 > 0.0 { ((px - ax) * hx + (py - ay) * hy) / len2 } else { 1.0 };
            sx = s;
            sy = s;
        }
    } else if name == "e" || name == "w" {
        sx = part(hx, px - ax);
    } else {
        sy = part(hy, py - ay);
    }
    (anchor, sx.max(MIN), sy.max(MIN))
}

/// Drehwinkel (rad) zwischen gedrücktem Punkt und Maus um die Mitte c, shift = 15°-Schritte (do_rotate)
pub fn rotate_angle(c: [f64; 2], down: [f64; 2], cur: [f64; 2], shift: bool) -> f64 {
    let a0 = crate::jsmath::atan2(down[1] - c[1], down[0] - c[0]);
    let a1 = crate::jsmath::atan2(cur[1] - c[1], cur[0] - c[0]);
    let angle = a1 - a0;
    if !shift {
        return angle;
    }
    let step = (15.0 * PI) / 180.0;
    (angle / step + 0.5).floor() * step
}

/// Winkel für die Anzeige: −180 … 180°, gegen den Uhrzeigersinn positiv
fn show_deg(angle: f64) -> String {
    let deg = (((angle * 180.0 / PI) % 360.0 + 540.0) % 360.0) - 180.0;
    format!("{}°", crate::jsmath::to_fixed(deg, 1))
}

/// Welcher Punkt der Auswahl beim Verschieben einrastet (find_grab_point): ein Eckpunkt/Mittelpunkt nahe der Maus,
/// sonst bei Raster-Fang die linke untere Ecke
pub fn grab_point(sel: &[&Value], down: [f64; 2], radius: f64, grid: bool, b: Option<&Bounds>) -> [f64; 2] {
    let mut best: Option<[f64; 2]> = None;
    let mut best_d = radius;
    let mut consider = |x: f64, y: f64| {
        let d = hypot2(x - down[0], y - down[1]);
        if d < best_d {
            best_d = d;
            best = Some([x, y]);
        }
    };
    for s in sel {
        let n = |k: &str| shapes::num(s, k);
        match s.get("type").and_then(Value::as_str).unwrap_or("") {
            "polyline" => {
                let pts = s.get("points").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                if pts.len() <= 4000 {
                    for p in pts {
                        consider(shapes::num(p, "x"), shapes::num(p, "y"));
                    }
                }
            }
            "circle" => consider(n("x"), n("y")),
            "line" | "arc" => {
                consider(n("x"), n("y"));
                consider(n("x") + n("w"), n("y") + n("h"));
            }
            _ => {}
        }
    }
    match (best, b) {
        (Some(p), _) => p,
        (None, Some(b)) if grid => [b.min_x, b.min_y],
        _ => down,
    }
}

/// Fang beim Verschieben: Umkreis, Objekte, Raster
pub struct SnapSet {
    pub radius: f64,
    pub objects: bool,
    pub grid: Option<f64>,
}

/// `lock`: nur entlang der Achse, auf der die Maus weiter gekommen ist
fn one_way(raw: [f64; 2], lock: bool) -> [f64; 2] {
    match raw {
        [x, y] if lock && x.abs() > y.abs() => [x, 0.0],
        [_, y] if lock => [0.0, y],
        r => r,
    }
}

/// Weg beim Verschieben (do_move): `raw` = Weg der Maus; eine Achse bei Shift/Ortho, sonst rastet der Greifpunkt ein.
/// Antwort: Weg und Fangpunkt
pub fn move_delta<S: std::borrow::Borrow<Value>>(list: &[S], exclude: &[&str], grab: [f64; 2], raw: [f64; 2], shift: bool, ortho: bool, sn: &SnapSet) -> ([f64; 2], Option<([f64; 2], &'static str)>) {
    let [mut dx, mut dy] = one_way(raw, shift || ortho);
    let (x, y, kind) = snap_point(list, grab[0] + dx, grab[1] + dy, sn.radius, sn.objects, sn.grid, exclude, &[], None);
    let on = kind != "none";
    if on && !shift {
        dx = x - grab[0];
        dy = y - grab[1];
    }
    ([dx, dy], on.then_some(([x, y], kind)))
}

/// Weg einer Pfeiltaste in Welt-Pixeln (nudge): 1 mm, Shift 10 mm, Alt 0,1 mm; mit Strg/⌘ nichts
pub fn nudge_by(k: Key, m: &Modifiers) -> Option<[f64; 2]> {
    if m.ctrl || m.command || m.mac_cmd {
        return None;
    }
    let d = MM_TO_PX * if m.shift { 10.0 } else if m.alt { 0.1 } else { 1.0 };
    Some(match k {
        Key::ArrowLeft => [-d, 0.0],
        Key::ArrowRight => [d, 0.0],
        Key::ArrowUp => [0.0, d],
        Key::ArrowDown => [0.0, -d],
        _ => return None,
    })
}

impl Editor {
    /// Auswahl aus dem Stand vor dem Ziehen neu rechnen (apply_from_originals); Eintrag beim Loslassen: end_move
    pub fn apply_from_start(&mut self, p: &mut Project, f: impl Fn(&mut Value)) {
        let Some(orig) = self.take_moving() else { return };
        let sel = self.sel.clone();
        let list = p.shapes_mut();
        for i in sel {
            if let (Some(o), Some(s)) = (orig.get(i), list.get_mut(i)) {
                let mut n = o.clone();
                f(&mut n);
                *s = n;
            }
        }
        self.put_moving(orig);
    }
    /// Ziehen verwerfen: alles wieder wie vorher (cancel_current). true = es wurde gezogen
    pub fn cancel_move(&mut self, p: &mut Project) -> bool {
        let Some(orig) = self.take_moving() else { return false };
        *p.shapes_mut() = orig;
        true
    }
}

// ------------------------------------------------------------------ Bedienung

impl App {
    /// Griffe am Bildschirm (leer ohne Auswahl). Schräg (3D): an den Ecken des Rahmens auf der Oberseite
    fn grip_list(&self, vr: Rect) -> Vec<(Grip, Pos2)> {
        let Some(b) = self.ed.bounds(&self.project) else { return Vec::new() };
        let scr = |x: f64, y: f64| self.view.to_screen(vr, x as f32, y as f32);
        if !self.d3_on() {
            return handles(scr(b.min_x, b.max_y), scr(b.max_x, b.min_y)).to_vec();
        }
        let [cx, cy] = center(&b);
        let c = scr(cx, cy);
        let out = |p: Pos2| p + (p - c).normalized() * PAD;
        let n = out(scr(cx, b.max_y));
        vec![
            ("nw", out(scr(b.min_x, b.max_y))),
            ("n", n),
            ("ne", out(scr(b.max_x, b.max_y))),
            ("e", out(scr(b.max_x, cy))),
            ("se", out(scr(b.max_x, b.min_y))),
            ("s", out(scr(cx, b.min_y))),
            ("sw", out(scr(b.min_x, b.min_y))),
            ("w", out(scr(b.min_x, cy))),
            ("rotate", n + (n - c).normalized() * ROTATE_OFFSET),
        ]
    }

    pub(crate) fn grip_hit(&self, vr: Rect, p: Pos2) -> bool {
        !self.ed.sel.is_empty() && handle_at(&self.grip_list(vr), p).is_some()
    }

    fn inside_frame(&self, vr: Rect, p: Pos2) -> bool {
        let Some(b) = self.ed.bounds(&self.project) else { return false };
        if self.d3_on() {
            let w = self.view.to_world(vr, p);
            let t = self.screen_dist(PAD as f64);
            return w[0] >= b.min_x - t && w[0] <= b.max_x + t && w[1] >= b.min_y - t && w[1] <= b.max_y + t;
        }
        let tl = self.view.to_screen(vr, b.min_x as f32, b.max_y as f32);
        let br = self.view.to_screen(vr, b.max_x as f32, b.min_y as f32);
        Rect::from_two_pos(tl, br).expand(PAD).contains(p)
    }

    /// Ziehen mit dem Auswahl-Werkzeug: Griff, Auswahl (Form oder Rahmen-Fläche) oder Auswahl-Rechteck
    pub(crate) fn grip_drag(&mut self, resp: &Response, vr: Rect, mods: Modifiers, origin: Option<Pos2>, tol: f64) {
        if resp.drag_started_by(egui::PointerButton::Primary) {
            if let Some(o) = origin {
                self.nudge_flush();
                self.st.drag = self.grip_start(vr, o, mods, tol);
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let cur = self.view.to_world(vr, pos);
                match self.st.drag {
                    Drag::Move(a) => self.grip_move(a, cur, mods),
                    Drag::Grip => self.grip_handle(cur, mods),
                    Drag::Band(a, _) => self.st.drag = Drag::Band(a, cur),
                    Drag::None => {}
                }
            }
        }
        if resp.drag_stopped() {
            match std::mem::replace(&mut self.st.drag, Drag::None) {
                d @ (Drag::Move(_) | Drag::Grip) => {
                    if matches!(d, Drag::Move(_)) {
                        // verbundene Formen folgen (contool.rs), im selben Rückgängig-Schritt
                        self.con_after_move_sel();
                    }
                    // Mitte auf einem anderen Bett: dorthin legen (bedgrid.rs, after_drop)
                    if !(matches!(d, Drag::Move(_)) && self.grid_drop()) {
                        self.ed.end_move(&mut self.project);
                    }
                    self.refresh(false);
                }
                Drag::Band(a, b) => {
                    if (a[0] - b[0]).abs() + (a[1] - b[1]).abs() > 1e-9 {
                        self.ed.band(&self.project, a, b, mods.shift);
                    }
                }
                Drag::None => {}
            }
            self.grip_clear();
        }
    }

    fn grip_clear(&mut self) {
        let g = &mut self.dt.grip;
        g.handle = None;
        g.label = None;
        g.snap = None;
        g.others = Vec::new();
        g.even = Default::default();
    }

    /// Maustaste gedrückt und gezogen: was wird gezogen? (on_mouse_down)
    fn grip_start(&mut self, vr: Rect, o: Pos2, mods: Modifiers, tol: f64) -> Drag {
        let a = self.view.to_world(vr, o);
        if !self.ed.sel.is_empty() {
            if let (Some(name), Some(b)) = (handle_at(&self.grip_list(vr), o), self.ed.bounds(&self.project)) {
                self.dt.grip.handle = Some((name, b, a));
                self.ed.begin_move(&self.project);
                return Drag::Grip;
            }
        }
        match edit::hit(&self.project, a[0], a[1], tol) {
            Some(i) if !self.ed.sel.contains(&i) => {
                self.ed.click(&self.project, Some(i), mods.shift, mods.alt);
                if mods.shift {
                    // Shift nimmt nur dazu, gezogen wird nicht
                    return Drag::None;
                }
            }
            Some(_) => {}
            None if self.inside_frame(vr, o) => {}
            None => return Drag::Band(a, a),
        }
        let sel = self.ed.selected(&self.project);
        let b = self.ed.bounds(&self.project);
        self.dt.grip.grab = grab_point(&sel, a, self.screen_dist(GRAB_PX), self.st.snap_grid, b.as_ref());
        self.dt.grip.start = b;
        self.dt.grip.others = if self.dt.opts.snap_objects { crate::evenspace::frames(self.project.shapes(), |i| self.ed.sel.contains(&i)) } else { Vec::new() };
        self.ed.begin_move(&self.project);
        Drag::Move(a)
    }

    fn grip_move(&mut self, down: [f64; 2], cur: [f64; 2], mods: Modifiers) {
        let sn = SnapSet { radius: self.screen_dist(SNAP_PX), objects: self.dt.opts.snap_objects, grid: self.st.snap_grid.then_some(self.st.grid_step) };
        let raw = [cur[0] - down[0], cur[1] - down[1]];
        // nur, was nahe am Greifpunkt liegt, kann ihn fangen
        let ([gx, gy], [wx, wy]) = (self.dt.grip.grab, one_way(raw, mods.shift || self.dt.opts.ortho));
        let close = if sn.objects { crate::facts::near(&self.project, gx + wx, gy + wy, sn.radius) } else { Vec::new() };
        let list: Vec<&Value> = close.iter().map(|&i| &self.project.shapes()[i]).collect();
        let ids: Vec<&str> = close.iter().filter(|i| self.ed.sel.contains(i)).filter_map(|&i| self.project.shapes()[i].get("id")?.as_str()).collect();
        let (mut d, mut snap) = move_delta(&list, &ids, self.dt.grip.grab, raw, mods.shift, self.dt.opts.ortho, &sn);
        // an die Hilfslinien: Kanten und Mitte der Auswahl (guides.rs); Punkte der Zeichnung gehen vor
        let lock = mods.shift || self.dt.opts.ortho;
        let mut even = crate::evenspace::Hit::default();
        if let (Some(b), true) = (self.dt.grip.start, snap.is_none_or(|s| s.1 == "grid")) {
            let along = raw[0].abs() > raw[1].abs();
            let free = [!lock || along, !lock || !along];
            let way = [if free[0] { raw[0] } else { 0.0 }, if free[1] { raw[1] } else { 0.0 }];
            let lines = self.guide_lines();
            let mut open = free;
            if let Some((n, at)) = crate::guides::snap_move(&lines, &b, way, d, free, sn.radius) {
                d = n;
                snap = Some((at, "guide"));
                let on = crate::guides::hits(&lines, &b, way, sn.radius);
                open = [free[0] && !on[0], free[1] && !on[1]];
            }
            // sonst auf gleichen Abstand, gleiche Kante oder gleiche Mitte wie die Nachbarn (evenspace.rs)
            let (all, m) = (&self.dt.grip.others, crate::evenspace::frame(&b));
            let near = crate::evenspace::nearest(all, &crate::evenspace::moved(&m, way));
            if let Some(h) = crate::evenspace::snap_move(all, &near, &m, way, d, open, sn.radius) {
                d = h.way;
                even = h;
                snap = snap.filter(|s| s.1 == "guide");
            }
        }
        self.ed.move_by(&mut self.project, d[0], d[1]);
        let f = |v: f64| crate::unitfld::fmt_len(v / MM_TO_PX, 2.0);
        self.dt.grip.label = Some(format!("Δ {} / {} {}", f(d[0]), f(d[1]), crate::unitfld::unit()));
        self.dt.grip.snap = snap;
        self.dt.grip.even = even;
        self.refresh(false);
    }

    fn grip_handle(&mut self, cur: [f64; 2], mods: Modifiers) {
        let Some((name, b, down)) = self.dt.grip.handle else { return };
        if name == "rotate" {
            let c = center(&b);
            let angle = rotate_angle(c, down, cur, mods.shift);
            self.ed.apply_from_start(&mut self.project, |s| shapes::rotate_shape(s, c[0], c[1], angle));
            self.dt.grip.label = Some(show_deg(angle));
        } else {
            let mid = mods.alt || mods.ctrl || mods.command;
            let ([ax, ay], mut sx, mut sy) = scale_by(name, &b, cur, mods.shift, mid);
            // gezogene Kante an die Hilfslinien (guides.rs)
            let has = |c: char| name.contains(c);
            let h = [if has('w') { b.min_x - ax } else if has('e') { b.max_x - ax } else { 0.0 }, if has('s') { b.min_y - ay } else if has('n') { b.max_y - ay } else { 0.0 }];
            let hit = crate::guides::snap_scale(&self.guide_lines(), [ax, ay], h, [sx, sy], name.len() == 2 && !mods.shift, self.screen_dist(SNAP_PX));
            self.dt.grip.snap = hit.map(|(n, at)| {
                [sx, sy] = n;
                (at, "guide")
            });
            self.ed.apply_from_start(&mut self.project, |s| shapes::scale_shape(s, ax, ay, sx, sy));
            let f = |v: f64| crate::unitfld::fmt_len(v / MM_TO_PX, 2.0);
            self.dt.grip.label = Some(format!("{} × {} {}", f((b.max_x - b.min_x) * sx), f((b.max_y - b.min_y) * sy), crate::unitfld::unit()));
        }
        self.refresh(false);
    }

    /// Escape oder Werkzeugwechsel beim Ziehen: alles wieder wie vorher
    pub(crate) fn grip_cancel(&mut self) -> bool {
        self.grip_clear();
        self.st.drag = Drag::None;
        let was = self.ed.cancel_move(&mut self.project);
        if was {
            self.refresh(false);
        }
        was
    }

    /// Mauszeiger beim Auswählen (update_cursor)
    pub(crate) fn grip_cursor(&self, vr: Rect, p: Option<Pos2>, tol: f64) -> CursorIcon {
        match self.st.drag {
            Drag::Move(_) => return CursorIcon::Move,
            Drag::Grip if self.dt.grip.handle.as_ref().is_some_and(|h| h.0 == "rotate") => return CursorIcon::Grabbing,
            Drag::Band(..) => return CursorIcon::Default,
            _ => {}
        }
        let name = self.dt.grip.handle.as_ref().map(|h| h.0).or_else(|| if self.ed.sel.is_empty() { None } else { handle_at(&self.grip_list(vr), p?) });
        match name {
            Some("nw" | "se") => CursorIcon::ResizeNwSe,
            Some("ne" | "sw") => CursorIcon::ResizeNeSw,
            Some("n" | "s") => CursorIcon::ResizeVertical,
            Some("e" | "w") => CursorIcon::ResizeHorizontal,
            Some(_) => CursorIcon::Grab,
            None => {
                let over = p.is_some_and(|p| {
                    let w = self.view.to_world(vr, p);
                    self.inside_frame(vr, p) || edit::hit(&self.project, w[0], w[1], tol).is_some()
                });
                if over { CursorIcon::Move } else { CursorIcon::Default }
            }
        }
    }

    /// Farbe der Auswahl: auf einem Laser-Bett die der gemeinsamen Laser-Ebene (Issue #47), sonst grün. Dazu die Farbe der
    /// gemeinsamen Zeichen-Ebene, wenn die Zeichnung in deren Farben gezeigt wird
    pub(crate) fn select_colors(&self) -> (Color32, Option<Color32>) {
        let Some(f) = crate::laserview::frame(crate::facts::kinds(&self.ed, &self.project).iter().map(|k| &self.project.shapes()[k.0])) else { return (SELECT, None) };
        let wood = self.a2.mat_view.is_some();
        let pale = self.light() || wood;
        // mehrere Ebenen: neutral. Im hellen Thema macht lighttheme.rs die Textfarbe dunkel, auf hellem Holz muss sie es schon sein
        let mixed = if wood && !self.light() { Color32::from_rgb(0x14, 0x14, 0x18) } else { crate::theme::TEXT };
        // auf Holz noch etwas dunkler, die Maserung schluckt dünne Linien
        let col = |c| crate::laserview::readable(c, pale).lerp_to_gamma(Color32::BLACK, if wood { 0.3 } else { 0.0 });
        (f.laser.map_or(mixed, col), f.drawing.map(col))
    }

    /// Rahmen, Griffe und Größe der Auswahl (draw_selection_frame in ovdraw.rs)
    pub(crate) fn grip_overlay(&self, p: &egui::Painter, vr: Rect) {
        let hs = self.grip_list(vr);
        let at = |n: &str| hs.iter().find(|h| h.0 == n).map(|h| h.1).unwrap_or(Pos2::ZERO);
        let Some(b) = self.ed.bounds(&self.project) else { return };
        let (select, outer) = self.select_colors();
        let line = Stroke::new(1.0, select.gamma_multiply(0.8));
        if let Some(c) = outer {
            // zweite Linie außen herum: die Zeichen-Ebene
            let q = ["nw", "ne", "se", "sw"].map(at);
            let mid = q.iter().fold(Vec2::ZERO, |a, v| a + v.to_vec2()) / 4.0;
            let far = |v: Pos2| v + (v.to_vec2() - mid).normalized() * 6.5;
            p.add(egui::Shape::closed_line(q.map(far).to_vec(), Stroke::new(1.2, c)));
        }
        p.extend(egui::Shape::dashed_line(&[at("nw"), at("ne"), at("se"), at("sw"), at("nw")], line, 4.0, 3.0));
        if self.ed.tool == Tool::Select {
            p.line_segment([at("n"), at("rotate")], line);
            let st = Stroke::new(1.5, select);
            for (n, h) in &hs {
                if *n == "rotate" {
                    p.circle(*h, 6.0, GRIP_FILL, st);
                    let arc: Vec<Pos2> = (0..=12).map(|i| { let a = i as f32 / 12.0 * std::f32::consts::PI * 1.5; *h + vec2(a.cos(), a.sin()) * 2.5 }).collect();
                    p.add(egui::Shape::line(arc, st));
                } else {
                    p.rect(Rect::from_center_size(*h, Vec2::splat(HANDLE_SIZE)), 0.0, GRIP_FILL, st, StrokeKind::Middle);
                }
            }
            if let Some(("rotate", b0, _)) = &self.dt.grip.handle {
                let c = center(b0);
                let c = self.view.to_screen(vr, c[0] as f32, c[1] as f32);
                p.line_segment([c - vec2(7.0, 0.0), c + vec2(7.0, 0.0)], st);
                p.line_segment([c - vec2(0.0, 7.0), c + vec2(0.0, 7.0)], st);
            }
        }
        let f = |v: f64| crate::unitfld::fmt_len(v / MM_TO_PX, 2.0);
        let text = format!("{} × {} {}", f(b.max_x - b.min_x), f(b.max_y - b.min_y), crate::unitfld::unit());
        let g = p.layout_no_wrap(text, crate::theme::mono(11.0), select);
        let to = at("sw") + vec2(0.0, if outer.is_some() { 12.0 } else { 8.0 });
        if self.view.d3.is_some() {
            // in 3D liegt der Text oft auf dem Werkstück: grün auf Holz ist sonst kaum zu lesen
            p.rect_filled(Rect::from_min_size(to, g.size()).expand2(vec2(5.0, 2.0)), 5, crate::theme::CANVAS_BG.gamma_multiply(0.85));
        }
        p.galley(to, g, select);
    }

    // ------------------------------------------------------------------ Pfeiltasten

    /// Pfeiltasten schieben die Auswahl. Läuft nach keyjog_poll: was dort zum Fahren genommen wurde, ist schon weg;
    /// Wiederholungen zählen nur für eine Taste, deren erstes Drücken hier ankam.
    pub(crate) fn nudge_keys(&mut self, ctx: &egui::Context) {
        let blocked = ctx.egui_wants_keyboard_input() || ctx.text_edit_focused() || ctx.memory(|m| m.top_modal_layer().is_some()) || egui::Popup::is_any_open(ctx) || self.text.is_open() || self.pick.is_open() || self.dt.typed.is_some();
        let (down, focused) = ctx.input(|i| (i.pointer.any_down(), i.viewport().focused != Some(false)));
        if blocked || down || !focused || self.st.drag != Drag::None {
            self.dt.grip.keys.clear();
            self.nudge_flush();
            return;
        }
        let mut steps: Vec<[f64; 2]> = Vec::new();
        let keys = &mut self.dt.grip.keys;
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                let egui::Event::Key { key, pressed, repeat, modifiers, .. } = e else { return true };
                if !pressed {
                    keys.retain(|k| k != key);
                    return true;
                }
                let Some(d) = nudge_by(*key, modifiers) else { return true };
                if !*repeat && !keys.contains(key) {
                    keys.push(*key);
                }
                if keys.contains(key) {
                    steps.push(d);
                }
                false
            });
        });
        let d = steps.iter().fold([0.0, 0.0], |a, d| [a[0] + d[0], a[1] + d[1]]);
        if !steps.is_empty() && !self.ed.sel.is_empty() {
            if self.dt.grip.nudge.is_none() {
                self.dt.grip.nudge = Some((self.project.active, self.project.shapes().to_vec()));
            }
            let sel = self.ed.sel.clone();
            let list = self.project.shapes_mut();
            for i in sel {
                if let Some(s) = list.get_mut(i) {
                    shapes::translate_shape(s, d[0], d[1]);
                }
            }
            self.refresh(false);
        }
        // losgelassen oder eine andere Taste (Strg+Z …): jetzt ist es ein Schritt
        let other = ctx.input(|i| i.events.iter().any(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_))));
        if self.dt.grip.keys.is_empty() || other {
            self.nudge_flush();
        }
    }

    /// die Schübe der gehaltenen Pfeiltaste als einen Rückgängig-Schritt eintragen
    pub(crate) fn nudge_flush(&mut self) {
        if let Some((bed, before)) = self.dt.grip.nudge.take() {
            if bed == self.project.active {
                self.ed.record_since(&mut self.project, before);
                self.refresh(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        json!({"id": id, "type": "polyline", "closed": true, "x": x, "y": y, "w": w, "h": h,
            "points": [{"x": x, "y": y}, {"x": x + w, "y": y}, {"x": x + w, "y": y + h}, {"x": x, "y": y + h}]})
    }
    const B: Bounds = Bounds { min_x: 10.0, min_y: 20.0, max_x: 50.0, max_y: 40.0 };

    #[test]
    fn handles_like_the_app() {
        let hs = handles(pos2(100.0, 50.0), pos2(200.0, 90.0));
        assert_eq!(hs[0], ("nw", pos2(90.0, 40.0)));
        assert_eq!(hs[4], ("se", pos2(210.0, 100.0)));
        assert_eq!(hs[8], ("rotate", pos2(150.0, 14.0)));
        assert_eq!(handle_at(&hs, pos2(96.0, 46.0)), Some("nw"));
        assert_eq!(handle_at(&hs, pos2(97.0, 46.0)), None);
        assert_eq!(handle_at(&hs, pos2(159.0, 14.0)), Some("rotate"));
    }

    #[test]
    fn scaling_keeps_the_ratio_unless_shift() {
        // rechte obere Ecke auf das Doppelte: Festpunkt unten links
        assert_eq!(scale_by("ne", &B, [90.0, 60.0], false, false), ([10.0, 20.0], 2.0, 2.0));
        // Projektion auf die Diagonale
        let (_, sx, sy) = scale_by("ne", &B, [90.0, 40.0], false, false);
        assert_eq!((sx, sy), (1.8, 1.8));
        assert_eq!(scale_by("ne", &B, [90.0, 40.0], true, false), ([10.0, 20.0], 2.0, 1.0));
        // Strg/Alt: von der Mitte
        assert_eq!(scale_by("e", &B, [70.0, 0.0], false, true), ([30.0, 30.0], 2.0, 1.0));
        assert_eq!(scale_by("s", &B, [0.0, 0.0], false, false), ([30.0, 40.0], 1.0, 2.0));
        // nie gespiegelt oder null
        assert_eq!(scale_by("w", &B, [80.0, 0.0], false, false), ([50.0, 30.0], 0.001, 1.0));
        // senkrechte Linie: Breite null teilt nicht durch null
        let v = Bounds { min_x: 5.0, min_y: 0.0, max_x: 5.0, max_y: 10.0 };
        assert_eq!(scale_by("ne", &v, [9.0, 20.0], true, false), ([5.0, 0.0], 1.0, 2.0));
    }

    #[test]
    fn rotating_snaps_to_15_degrees() {
        let a = rotate_angle([0.0, 0.0], [0.0, 10.0], [-10.0, 0.0], false);
        assert!((a - PI / 2.0).abs() < 1e-12);
        let a = rotate_angle([0.0, 0.0], [10.0, 0.0], [10.0, 2.0], true);
        assert!((a.to_degrees() - 15.0).abs() < 1e-9);
        assert_eq!(show_deg(PI / 2.0), "90.0°");
        assert_eq!(show_deg((270.0f64).to_radians()), "-90.0°");
    }

    #[test]
    fn moving_snaps_to_objects_and_grid_and_locks_the_axis() {
        let list = [rect("a", 0.0, 0.0, 20.0, 20.0), rect("b", 100.0, 0.0, 20.0, 20.0)];
        let on = SnapSet { radius: 5.0, objects: true, grid: None };
        // rechte untere Ecke von a nahe der linken unteren von b
        let (d, s) = move_delta(&list, &["a"], [20.0, 0.0], [78.0, 1.0], false, false, &on);
        assert_eq!((d, s.unwrap().1), ([80.0, 0.0], "point"));
        // frei ohne Fang in der Nähe; die Auswahl selbst zählt nicht
        assert_eq!(move_delta(&list, &["a"], [20.0, 0.0], [1.0, 2.0], false, false, &on), ([1.0, 2.0], None));
        // Shift: nur eine Achse, und der Fang zieht nicht
        assert_eq!(move_delta(&list, &["a"], [20.0, 0.0], [78.0, 1.0], true, false, &on).0, [78.0, 0.0]);
        // Raster 1 mm = 2 Welt-Pixel
        let grid = SnapSet { radius: 5.0, objects: false, grid: Some(1.0) };
        assert_eq!(move_delta(&list, &["a"], [0.0, 0.0], [4.9, -3.2], false, false, &grid).0, [4.0, -4.0]);
        // Greifpunkt: Ecke nahe der Maus, sonst bei Raster die linke untere Ecke
        let b = Bounds { min_x: 0.0, min_y: 0.0, max_x: 20.0, max_y: 20.0 };
        assert_eq!(grab_point(&[&list[0]], [18.0, 19.0], 5.0, true, Some(&b)), [20.0, 20.0]);
        assert_eq!(grab_point(&[&list[0]], [10.0, 10.0], 5.0, true, Some(&b)), [0.0, 0.0]);
        assert_eq!(grab_point(&[&list[0]], [10.0, 10.0], 5.0, false, Some(&b)), [10.0, 10.0]);
    }

    #[test]
    fn arrows_nudge_one_ten_and_a_tenth() {
        let m = Modifiers::NONE;
        assert_eq!(nudge_by(Key::ArrowLeft, &m), Some([-2.0, 0.0]));
        assert_eq!(nudge_by(Key::ArrowUp, &Modifiers::SHIFT), Some([0.0, 20.0]));
        assert_eq!(nudge_by(Key::ArrowDown, &Modifiers::ALT), Some([0.0, -0.2]));
        assert_eq!(nudge_by(Key::ArrowDown, &Modifiers::COMMAND), None);
        assert_eq!(nudge_by(Key::PageUp, &m), None);
    }

    /// Griff ziehen = ein Schritt, Gruppen-Kennung bleibt, Escape stellt alles zurück
    #[test]
    fn a_handle_drag_is_one_step() {
        let mut p = Project::empty();
        let mut a = rect("a", 10.0, 20.0, 40.0, 20.0);
        a["groupId"] = json!("grp-1");
        *p.shapes_mut() = vec![a, rect("b", 200.0, 0.0, 10.0, 10.0)];
        let start = p.shapes().to_vec();
        let mut ed = Editor::new(3);
        ed.sel = [0].into();
        ed.begin_move(&p);
        for x in [60.0, 70.0, 90.0] {
            let ([ax, ay], sx, sy) = scale_by("e", &B, [x, 0.0], false, false);
            ed.apply_from_start(&mut p, |s| shapes::scale_shape(s, ax, ay, sx, sy));
        }
        ed.end_move(&mut p);
        assert_eq!(ed.steps().len(), 1);
        assert_eq!((p.shapes()[0]["w"].as_f64(), p.shapes()[0]["h"].as_f64()), (Some(80.0), Some(20.0)));
        assert_eq!(p.shapes()[0]["groupId"], json!("grp-1"));
        assert_eq!(p.shapes()[1], start[1]);
        assert!(ed.undo(&mut p));
        assert_eq!(p.shapes(), start.as_slice());
        ed.sel = [0].into();
        ed.begin_move(&p);
        ed.apply_from_start(&mut p, |s| shapes::rotate_shape(s, 30.0, 30.0, 1.0));
        assert!(ed.cancel_move(&mut p));
        assert_eq!(p.shapes(), start.as_slice());
    }
}
