//! KURVE ZEICHNEN (STIFT) UND PUNKTE BEARBEITEN WIE IN DER APP (src-ui/bezedit.rs; Punkte aus den Knoten mit flatten in
//! editmath.rs, wie flattenNow im Fenster).
//!
//!  Stift            Klick = Ecke, ziehen = runder Knoten; Klick auf den ersten Knoten schließt, Doppelklick/Enter = offen fertig
//!  Punkte           Klick auf eine Form: ihre Knoten erscheinen. Knoten/Griffe ziehen, Linie dazwischen ziehen = biegen,
//!                   Doppelklick auf Knoten = Ecke ↔ rund, auf Linie = Knoten einfügen, Entf = Knoten löschen (Alt = Griff
//!                   einzeln, Knoten wird spitz)
//! Ein fertiger Zug (Loslassen, Doppelklick, Entf) ist ein Rückgängig-Schritt.
use crate::edit::{self, Tool};
use crate::editmath;
use crate::gcodesim::hypot2;
use crate::shapes;
use crate::App;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Stroke, StrokeKind};
use serde_json::{json, Value};

const GREEN: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);
const HANDLE: Color32 = Color32::from_rgb(0xff, 0xb0, 0x20);

enum Grab {
    Node(usize),
    /// Griff "hi" oder "ho" am Knoten
    Handle(usize, &'static str),
    /// Linie biegen: Abschnitt i und die Knoten beim Drücken
    Bend(usize, Vec<Value>),
}

#[derive(Default)]
pub struct NodeState {
    /// Form, deren Knoten gezeigt werden (Kennung)
    target: Option<String>,
    sel: Option<usize>,
    grab: Option<Grab>,
    down: [f64; 2],
    /// Formen beim Drücken: daraus wird beim Loslassen ein Rückgängig-Schritt
    before: Option<Vec<Value>>,
    /// Stift: gesetzte Knoten, Maus, gerade gezogen
    pen: Vec<Value>,
    mouse: Option<[f64; 2]>,
    dragging: bool,
}

impl NodeState {
    /// wird gerade ein Punkt gezogen?
    pub(crate) fn dragging(&self) -> bool {
        self.before.is_some()
    }
}

fn n(v: &Value, k: &str) -> f64 {
    shapes::num(v, k)
}
fn pt(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}
fn has(v: &Value, k: &str) -> bool {
    v.get(k).is_some_and(|h| shapes::truthy(Some(h)))
}
fn set(v: &mut Value, k: &str, val: Value) {
    if let Some(o) = v.as_object_mut() {
        o.insert(k.into(), val);
    }
}
fn del(v: &mut Value, k: &str) {
    if let Some(o) = v.as_object_mut() {
        o.shift_remove(k);
    }
}

/// Knoten → Punkte (flattenNow im Fenster)
pub fn flatten(nodes: &[Value], closed: bool) -> Vec<[f64; 2]> {
    let list: Vec<editmath::BezNode> = nodes.iter().filter_map(|q| serde_json::from_value(q.clone()).ok()).collect();
    editmath::flatten(&list, closed).into_iter().map(|q| [q.x, q.y]).collect()
}

/// Punkte aus den Knoten neu berechnen (sync_points)
pub fn sync_points(s: &mut Value) {
    let Some(bez) = s.get("bez").and_then(Value::as_array).filter(|b| !b.is_empty()) else { return };
    let pts = flatten(bez, shapes::truthy(s.get("closed")));
    set(s, "points", Value::Array(pts.iter().map(|q| pt(q[0], q[1])).collect()));
    shapes::update_polyline_bounds(s);
}

/// Form zum Bearbeiten vorbereiten: Kreis → 4 runde Knoten, Rechteck/Linie/Polylinie → Ecken (ensure_bez)
pub fn ensure_bez(s: &mut Value) -> bool {
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    if ty == "image" || has(s, "isText") {
        return false;
    }
    if s.get("bez").and_then(Value::as_array).is_some_and(|b| !b.is_empty()) {
        return true;
    }
    if ty == "circle" {
        let r = n(s, "w").abs();
        let k = 0.5523 * r;
        let (cx, cy) = (n(s, "x"), n(s, "y"));
        let node = |x: f64, y: f64, hi: (f64, f64), ho: (f64, f64)| json!({ "x": x, "y": y, "hi": pt(hi.0, hi.1), "ho": pt(ho.0, ho.1), "smooth": true });
        let list = vec![
            node(cx + r, cy, (cx + r, cy - k), (cx + r, cy + k)),
            node(cx, cy + r, (cx + k, cy + r), (cx - k, cy + r)),
            node(cx - r, cy, (cx - r, cy + k), (cx - r, cy - k)),
            node(cx, cy - r, (cx - k, cy - r), (cx + k, cy - r)),
        ];
        set(s, "bez", Value::Array(list));
        set(s, "type", json!("polyline"));
        set(s, "closed", json!(true));
        sync_points(s);
        return true;
    }
    if ty == "rect" || ty == "line" {
        shapes::convert_to_polyline(s);
    }
    let pts = s.get("points").and_then(Value::as_array).cloned().unwrap_or_default();
    if s.get("type").and_then(Value::as_str) != Some("polyline") || pts.is_empty() {
        return false;
    }
    set(s, "bez", Value::Array(pts.iter().map(|q| pt(n(q, "x"), n(q, "y"))).collect()));
    true
}

fn xy(v: &Value) -> [f64; 2] {
    [n(v, "x"), n(v, "y")]
}
/// Kontrollpunkte des Abschnitts i → i+1
fn segment(nodes: &[Value], i: usize) -> [[f64; 2]; 4] {
    let (a, b) = (&nodes[i], &nodes[(i + 1) % nodes.len()]);
    let ah = a.get("ho").filter(|h| shapes::truthy(Some(h))).map(xy).unwrap_or(xy(a));
    let bh = b.get("hi").filter(|h| shapes::truthy(Some(h))).map(xy).unwrap_or(xy(b));
    [xy(a), ah, bh, xy(b)]
}
fn is_straight(nodes: &[Value], i: usize) -> bool {
    !has(&nodes[i], "ho") && !has(&nodes[(i + 1) % nodes.len()], "hi")
}
fn seg_count(nodes: &[Value], closed: bool) -> usize {
    if closed {
        nodes.len()
    } else {
        nodes.len().saturating_sub(1)
    }
}
fn cubic(s: &[[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let f = |k: usize| u * u * u * s[0][k] + 3.0 * u * u * t * s[1][k] + 3.0 * u * t * t * s[2][k] + t * t * t * s[3][k];
    [f(0), f(1)]
}

/// Abschnitt i bei t teilen (de Casteljau) → neuer Knoten mit passenden Tangenten
pub fn insert_at(nodes: &mut Vec<Value>, i: usize, t: f64) {
    let [a, b, c, d] = segment(nodes, i);
    let j = (i + 1) % nodes.len();
    if is_straight(nodes, i) {
        nodes.insert(i + 1, pt(a[0] + (d[0] - a[0]) * t, a[1] + (d[1] - a[1]) * t));
        return;
    }
    let l = |p: [f64; 2], q: [f64; 2]| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    let (ab, bc, cd) = (l(a, b), l(b, c), l(c, d));
    let (abc, bcd) = (l(ab, bc), l(bc, cd));
    let m = l(abc, bcd);
    set(&mut nodes[i], "ho", pt(ab[0], ab[1]));
    set(&mut nodes[j], "hi", pt(cd[0], cd[1]));
    nodes.insert(i + 1, json!({ "x": m[0], "y": m[1], "hi": pt(abc[0], abc[1]), "ho": pt(bcd[0], bcd[1]), "smooth": true }));
}

/// nächster Punkt auf der Kontur: Abschnitt, t, Abstand (Welt)
pub fn nearest_on_path(nodes: &[Value], closed: bool, p: [f64; 2]) -> Option<(usize, f64, f64)> {
    let mut best: Option<(usize, f64, f64)> = None;
    for i in 0..seg_count(nodes, closed) {
        let sg = segment(nodes, i);
        let steps = if is_straight(nodes, i) { 40.0 } else { 80.0 };
        let mut k = 0.0;
        while k <= steps {
            let q = cubic(&sg, k / steps);
            let d = hypot2(q[0] - p[0], q[1] - p[1]);
            if best.is_none_or(|b| d < b.2) {
                best = Some((i, k / steps, d));
            }
            k += 1.0;
        }
    }
    best
}

/// Knoten ziehen (node_move): Knoten mit Griffen, ein Griff (glatt: Gegenseite folgt), Linie biegen
fn move_grab(nodes: &mut [Value], grab: &Grab, down: [f64; 2], w: [f64; 2], alt: bool) {
    let len = nodes.len();
    match grab {
        Grab::Node(i) => {
            let p = &mut nodes[*i];
            let (dx, dy) = (w[0] - n(p, "x"), w[1] - n(p, "y"));
            let (x, y) = (n(p, "x") + dx, n(p, "y") + dy);
            set(p, "x", json!(x));
            set(p, "y", json!(y));
            for k in ["hi", "ho"] {
                if has(p, k) {
                    let h = xy(&p[k]);
                    set(p, k, pt(h[0] + dx, h[1] + dy));
                }
            }
        }
        Grab::Handle(i, k) => {
            let p = &mut nodes[*i];
            set(p, k, pt(w[0], w[1]));
            if alt {
                set(p, "smooth", json!(false));
            }
            // glatt: Gegenseite zeigt in die Gegenrichtung und behält ihre Länge
            let o = if *k == "hi" { "ho" } else { "hi" };
            if has(p, "smooth") && has(p, o) {
                let (px, py) = (n(p, "x"), n(p, "y"));
                let other = xy(&p[o]);
                let l = hypot2(other[0] - px, other[1] - py);
                let (vx, vy) = (px - w[0], py - w[1]);
                let vl = hypot2(vx, vy);
                let vl = if vl != 0.0 && !vl.is_nan() { vl } else { 1.0 };
                set(p, o, pt(px + (vx / vl) * l, py + (vy / vl) * l));
            }
        }
        Grab::Bend(i, start) => {
            // beide inneren Kontrollpunkte um d verschieben → die Kurvenmitte wandert um ¾·d, also d = 4/3 · Mausweg
            let (a, b) = (&start[*i], &start[(*i + 1) % start.len()]);
            let (ax, ay, bx, by) = (n(a, "x"), n(a, "y"), n(b, "x"), n(b, "y"));
            let p1 = if has(a, "ho") { xy(&a["ho"]) } else { [ax + (bx - ax) / 3.0, ay + (by - ay) / 3.0] };
            let p2 = if has(b, "hi") { xy(&b["hi"]) } else { [ax + ((bx - ax) * 2.0) / 3.0, ay + ((by - ay) * 2.0) / 3.0] };
            let d = (((w[0] - down[0]) * 4.0) / 3.0, ((w[1] - down[1]) * 4.0) / 3.0);
            set(&mut nodes[*i], "ho", pt(p1[0] + d.0, p1[1] + d.1));
            set(&mut nodes[(*i + 1) % len], "hi", pt(p2[0] + d.0, p2[1] + d.1));
        }
    }
}

/// Doppelklick auf Knoten i: Ecke ↔ rund
pub fn toggle_node(nodes: &mut [Value], i: usize, closed: bool) {
    let nl = nodes.len();
    if has(&nodes[i], "hi") || has(&nodes[i], "ho") {
        let p = &mut nodes[i];
        del(p, "hi");
        del(p, "ho");
        set(p, "smooth", json!(false));
        return;
    }
    let prev = xy(&nodes[(i + nl - 1) % nl]);
    let next = xy(&nodes[(i + 1) % nl]);
    let has_prev = closed || i > 0;
    let has_next = closed || i < nl - 1;
    let [px, py] = xy(&nodes[i]);
    let mut dx = (if has_next { next[0] } else { px }) - (if has_prev { prev[0] } else { px });
    let mut dy = (if has_next { next[1] } else { py }) - (if has_prev { prev[1] } else { py });
    let l = hypot2(dx, dy);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    dx /= l;
    dy /= l;
    let lp = if has_prev { hypot2(px - prev[0], py - prev[1]) / 3.0 } else { 0.0 };
    let ln = if has_next { hypot2(next[0] - px, next[1] - py) / 3.0 } else { 0.0 };
    let p = &mut nodes[i];
    if has_prev {
        set(p, "hi", pt(px - dx * lp, py - dy * lp));
    }
    if has_next {
        set(p, "ho", pt(px + dx * ln, py + dy * ln));
    }
    set(p, "smooth", json!(true));
}

/// Stift fertig: doppelte Knoten am Ende weg, dann die Form (pen_finish); None = zu wenige Knoten
pub fn pen_shape(seed: &mut u64, mut nodes: Vec<Value>, close: bool, same: f64) -> Option<Value> {
    while nodes.len() >= 2 {
        let (a, b) = (xy(&nodes[nodes.len() - 1]), xy(&nodes[nodes.len() - 2]));
        if hypot2(a[0] - b[0], a[1] - b[1]) < same {
            nodes.pop();
        } else {
            break;
        }
    }
    if nodes.len() < 2 || (close && nodes.len() < 3) {
        return None;
    }
    let pts: Vec<shapes::Pt> = flatten(&nodes, close).into_iter().map(|q| shapes::Pt { x: q[0], y: q[1] }).collect();
    let mut s = edit::polyline(seed, &pts, close, if close { "outside" } else { "on-line" });
    set(&mut s, "bez", Value::Array(nodes));
    Some(s)
}

impl App {
    fn ne_index(&self) -> Option<usize> {
        let id = self.cv.node.target.as_deref()?;
        self.project.shapes().iter().position(|s| s.get("id").and_then(Value::as_str) == Some(id))
    }
    fn ne_nodes(&self) -> Option<(usize, Vec<Value>, bool)> {
        let i = self.ne_index()?;
        let s = &self.project.shapes()[i];
        let b = s.get("bez").and_then(Value::as_array).filter(|b| !b.is_empty())?;
        Some((i, b.clone(), shapes::truthy(s.get("closed"))))
    }
    /// Knoten zurück in die Form und Punkte neu
    fn ne_store(&mut self, i: usize, nodes: Vec<Value>) {
        if let Some(s) = self.project.shapes_mut().get_mut(i) {
            set(s, "bez", Value::Array(nodes));
            sync_points(s);
        }
    }
    fn scr_d(&self, vr: Rect, w: [f64; 2], s: Pos2) -> f32 {
        self.view.to_screen(vr, w[0] as f32, w[1] as f32).distance(s)
    }
    fn ne_record(&mut self) {
        if let Some(before) = self.cv.node.before.take() {
            self.ed.record_since(&mut self.project, before);
        }
        self.refresh(false);
    }

    pub(crate) fn ne_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) {
        let (pressed, released, alt, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.modifiers.alt, i.pointer.primary_down()));
        let hover = resp.hover_pos().or_else(|| ui.input(|i| i.pointer.latest_pos()));
        let Some(sp) = hover else { return };
        let raw = self.view.to_world(vr, sp);
        if self.ed.tool == Tool::Pen {
            let world = if self.cv.node.dragging { raw } else { self.snap_full(raw).0 };
            if pressed && resp.hovered() {
                let first = self.cv.node.pen.first().map(xy);
                if self.cv.node.pen.len() >= 2 && first.is_some_and(|f| self.scr_d(vr, f, sp) < 9.0) {
                    self.pen_finish(true);
                    return;
                }
                self.cv.node.pen.push(pt(world[0], world[1]));
                self.cv.node.dragging = true;
            }
            self.cv.node.mouse = Some(world);
            if self.cv.node.dragging && down {
                let min = self.screen_dist(3.0);
                if let Some(p) = self.cv.node.pen.last_mut() {
                    let [px, py] = xy(p);
                    if hypot2(world[0] - px, world[1] - py) >= min {
                        // ziehen = runder Knoten: Tangente nach vorne zur Maus, nach hinten gespiegelt
                        set(p, "ho", pt(world[0], world[1]));
                        set(p, "hi", pt(2.0 * px - world[0], 2.0 * py - world[1]));
                        set(p, "smooth", json!(true));
                    }
                }
            }
            if released {
                self.cv.node.dragging = false;
            }
            if resp.double_clicked() {
                self.pen_finish(false);
            }
            return;
        }
        // Punkte bearbeiten
        if resp.double_clicked() {
            self.node_dbl_click(raw, sp, vr);
            return;
        }
        if pressed && resp.hovered() {
            self.cv.node.before = Some(self.project.shapes().to_vec());
            self.node_down(raw, sp, vr);
        }
        if down && self.cv.node.grab.is_some() && resp.dragged() {
            if let (Some((i, mut nodes, _)), Some(g)) = (self.ne_nodes(), self.cv.node.grab.as_ref()) {
                let node = if let Grab::Node(k) = g { Some(*k) } else { None };
                let prev = node.and_then(|_| self.con_snapshot(i));
                move_grab(&mut nodes, g, self.cv.node.down, raw, alt);
                self.ne_store(i, nodes);
                // Bedingungen (contool.rs): nachrechnen, der gezogene Punkt bleibt bei der Maus
                if let (Some(k), Some(prev)) = (node, prev) {
                    self.con_after_node(i, k, &prev);
                }
                self.refresh(false);
            }
        }
        if released && self.cv.node.before.is_some() {
            self.cv.node.grab = None;
            self.ne_record();
        }
    }

    fn node_down(&mut self, w: [f64; 2], sp: Pos2, vr: Rect) {
        self.cv.node.down = w;
        if let Some((_, nodes, closed)) = self.ne_nodes() {
            // 1. Griffe des gewählten Knotens
            if let Some(s) = self.cv.node.sel.filter(|&s| s < nodes.len()) {
                for k in ["hi", "ho"] {
                    if has(&nodes[s], k) && self.scr_d(vr, xy(&nodes[s][k]), sp) < 8.0 {
                        self.cv.node.grab = Some(Grab::Handle(s, k));
                        return;
                    }
                }
            }
            // 2. Knoten
            let (mut bi, mut bd) = (None, 9.0);
            for (i, p) in nodes.iter().enumerate() {
                let d = self.scr_d(vr, xy(p), sp);
                if d < bd {
                    bd = d;
                    bi = Some(i);
                }
            }
            if let Some(i) = bi {
                self.cv.node.sel = Some(i);
                self.cv.node.grab = Some(Grab::Node(i));
                return;
            }
            // 3. Linie dazwischen → biegen
            if let Some((i, _, d)) = nearest_on_path(&nodes, closed, w) {
                if d < self.screen_dist(7.0) {
                    self.cv.node.grab = Some(Grab::Bend(i, nodes.clone()));
                    return;
                }
            }
        }
        // andere Form anklicken → wird bearbeitet
        if let Some(i) = edit::hit(&self.project, w[0], w[1], self.screen_dist(6.0)).filter(|&i| !self.guard_linked(i)) {
            let mut s = self.project.shapes()[i].clone();
            if ensure_bez(&mut s) {
                self.cv.node.target = s.get("id").and_then(Value::as_str).map(String::from);
                self.project.shapes_mut()[i] = s;
                self.cv.node.sel = None;
                self.ed.sel = [i].into();
                return;
            }
        }
        self.cv.node.target = None;
        self.cv.node.sel = None;
    }

    fn node_dbl_click(&mut self, w: [f64; 2], sp: Pos2, vr: Rect) {
        let Some((i, mut nodes, closed)) = self.ne_nodes() else { return };
        let before = self.cv.node.before.take().unwrap_or_else(|| self.project.shapes().to_vec());
        self.cv.node.grab = None;
        if let Some(k) = (0..nodes.len()).find(|&k| self.scr_d(vr, xy(&nodes[k]), sp) < 9.0) {
            toggle_node(&mut nodes, k, closed);
            self.cv.node.sel = Some(k);
        } else if let Some((k, t, d)) = nearest_on_path(&nodes, closed, w) {
            if !(d < self.screen_dist(8.0) && t > 0.001 && t < 0.999) {
                return;
            }
            insert_at(&mut nodes, k, t);
            self.cv.node.sel = Some(k + 1);
        } else {
            return;
        }
        self.ne_store(i, nodes);
        self.cv.node.before = Some(before);
        self.ne_record();
    }

    fn pen_finish(&mut self, close: bool) {
        let nodes = std::mem::take(&mut self.cv.node.pen);
        self.cv.node.dragging = false;
        let same = self.screen_dist(2.0);
        if let Some(s) = pen_shape(&mut self.ed.seed, nodes, close, same) {
            self.ed.add(&mut self.project, vec![s]);
            self.refresh(false);
        }
    }

    /// Entf: gewählten Knoten löschen; Enter: Stift offen fertig
    pub(crate) fn ne_key(&mut self, key: &str) -> bool {
        if self.ed.tool == Tool::Pen {
            if key == "enter" && !self.cv.node.pen.is_empty() {
                self.pen_finish(false);
                return true;
            }
            return false;
        }
        if key != "delete" {
            return false;
        }
        let Some((i, mut nodes, closed)) = self.ne_nodes() else { return false };
        let Some(sel) = self.cv.node.sel.filter(|&s| s < nodes.len()) else { return false };
        let min = if closed { 3 } else { 2 };
        if nodes.len() <= min {
            return true; // nicht die ganze Form löschen
        }
        let before = self.project.shapes().to_vec();
        nodes.remove(sel);
        self.cv.node.sel = Some(sel.min(nodes.len() - 1));
        self.ne_store(i, nodes);
        self.cv.node.before = Some(before);
        self.ne_record();
        true
    }

    /// Werkzeug gewechselt: Stift-Knoten und gezeigte Knoten verwerfen (die Form bleibt ausgewählt)
    pub(crate) fn ne_cancel(&mut self) {
        self.cv.node = NodeState::default();
    }

    pub(crate) fn ne_escape(&mut self) -> bool {
        if !self.cv.node.pen.is_empty() {
            self.cv.node.pen.clear();
            self.cv.node.dragging = false;
            return true;
        }
        if self.cv.node.target.is_some() {
            self.cv.node.target = None;
            self.cv.node.sel = None;
            return true;
        }
        false
    }

    pub(crate) fn ne_overlay(&self, p: &egui::Painter, vr: Rect) {
        let scr = |q: [f64; 2]| self.view.to_screen(vr, q[0] as f32, q[1] as f32);
        let trace = |pts: &[[f64; 2]], closed: bool, st: Stroke| {
            let mut s: Vec<Pos2> = pts.iter().map(|q| scr(*q)).collect();
            if closed && s.len() > 2 {
                s.push(s[0]);
            }
            p.add(egui::Shape::line(s, st));
        };
        let draw_nodes = |nodes: &[Value], closed: bool, sel: Option<usize>| {
            trace(&flatten(nodes, closed), closed, Stroke::new(1.4, GREEN.gamma_multiply(0.9)));
            let nl = nodes.len();
            if let Some(s) = sel {
                let mut show: Vec<usize> = Vec::new();
                for d in [0i64, -1, 1] {
                    let i = s as i64 + d;
                    let i = if closed { (i + nl as i64) % nl as i64 } else { i };
                    if i >= 0 && (i as usize) < nl && !show.contains(&(i as usize)) {
                        show.push(i as usize);
                    }
                }
                for i in show {
                    let ps = scr(xy(&nodes[i]));
                    for k in ["hi", "ho"] {
                        if has(&nodes[i], k) {
                            let hs = scr(xy(&nodes[i][k]));
                            p.line_segment([ps, hs], Stroke::new(1.0, HANDLE));
                            p.circle_filled(hs, 3.5, HANDLE);
                        }
                    }
                }
            }
            // Knoten: Ecke = Quadrat, rund = Kreis, gewählter grün gefüllt
            for (i, q) in nodes.iter().enumerate() {
                let c = scr(xy(q));
                let fill = if Some(i) == sel { GREEN } else { Color32::WHITE };
                if has(q, "hi") || has(q, "ho") {
                    p.circle_filled(c, 4.0, fill);
                    p.circle_stroke(c, 4.0, Stroke::new(1.2, GREEN));
                } else {
                    let r = Rect::from_center_size(c, egui::vec2(7.0, 7.0));
                    p.rect_filled(r, 0.0, fill);
                    p.rect_stroke(r, 0.0, Stroke::new(1.2, GREEN), StrokeKind::Middle);
                }
            }
        };
        if self.ed.tool == Tool::Node {
            if let Some((_, nodes, closed)) = self.ne_nodes() {
                draw_nodes(&nodes, closed, self.cv.node.sel);
            }
        } else if !self.cv.node.pen.is_empty() {
            let mut all = self.cv.node.pen.clone();
            if let Some(m) = self.cv.node.mouse {
                all.push(pt(m[0], m[1]));
            }
            trace(&flatten(&all, false), false, Stroke::new(1.6, GREEN));
            draw_nodes(&self.cv.node.pen, false, Some(self.cv.node.pen.len() - 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_becomes_four_round_nodes() {
        let mut s = json!({ "id": "c", "type": "circle", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0, "millingMode": "outside" });
        assert!(ensure_bez(&mut s));
        assert_eq!(s["type"], "polyline");
        assert_eq!(s["bez"].as_array().unwrap().len(), 4);
        assert_eq!(s["bez"][0]["hi"], json!({ "x": 10.0, "y": -5.523 }));
        let pts = s["points"].as_array().unwrap();
        assert!(pts.len() > 20);
        // Punkte liegen (fast) auf dem Kreis
        for q in pts {
            let r = hypot2(n(q, "x"), n(q, "y"));
            assert!((r - 10.0).abs() < 0.03, "{r}");
        }
        let mut img = json!({ "type": "image" });
        assert!(!ensure_bez(&mut img));
    }

    #[test]
    fn insert_toggle_and_bend() {
        let mut nodes = vec![pt(0.0, 0.0), pt(100.0, 0.0)];
        let (i, t, d) = nearest_on_path(&nodes, false, [50.0, 3.0]).unwrap();
        assert_eq!((i, t, d), (0, 0.5, 3.0));
        insert_at(&mut nodes, 0, 0.5);
        assert_eq!(nodes[1], pt(50.0, 0.0));
        toggle_node(&mut nodes, 1, false);
        assert_eq!(nodes[1]["hi"], pt(50.0 - 50.0 / 3.0, 0.0));
        assert_eq!(nodes[1]["smooth"], json!(true));
        // runden Knoten ziehen: die Gegenseite spiegelt
        move_grab(&mut nodes, &Grab::Handle(1, "ho"), [0.0, 0.0], [60.0, 10.0], false);
        let hi = xy(&nodes[1]["hi"]);
        assert!((hi[0] - (50.0 - 50.0 / 3.0 * 10.0 / hypot2(10.0, 10.0))).abs() < 1e-9);
        toggle_node(&mut nodes, 1, false);
        assert!(!has(&nodes[1], "hi") && nodes[1]["smooth"] == json!(false));
        // Linie biegen: Mitte der Kurve folgt der Maus
        let start = nodes.clone();
        move_grab(&mut nodes, &Grab::Bend(0, start), [25.0, 0.0], [25.0, 30.0], false);
        let mid = cubic(&segment(&nodes, 0), 0.5);
        assert!((mid[1] - 30.0).abs() < 1e-9, "{mid:?}");
    }

    #[test]
    fn pen_makes_a_curve_with_nodes() {
        let mut seed = 9;
        let nodes = vec![pt(0.0, 0.0), json!({ "x": 50.0, "y": 0.0, "ho": pt(60.0, 20.0), "hi": pt(40.0, -20.0), "smooth": true }), pt(100.0, 0.0), pt(100.0, 0.5)];
        let s = pen_shape(&mut seed, nodes, false, 1.0).unwrap();
        assert_eq!(s["bez"].as_array().unwrap().len(), 3, "doppelter Knoten vom Doppelklick fällt weg");
        assert_eq!((s["closed"].as_bool(), s["millingMode"].as_str()), (Some(false), Some("on-line")));
        assert!(s["points"].as_array().unwrap().len() > 3);
        assert!(pen_shape(&mut seed, vec![pt(0.0, 0.0), pt(10.0, 0.0)], true, 1.0).is_none());
        let c = pen_shape(&mut seed, vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0)], true, 1.0).unwrap();
        assert_eq!((c["closed"].as_bool(), c["millingMode"].as_str()), (Some(true), Some("outside")));
    }
}
