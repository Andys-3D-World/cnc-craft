//! WEICHE KURVE zwischen zwei offenen Enden (Werkzeug „blend“ bei den Kurven): erstes Ende anklicken, zweites Ende
//! anklicken. Die Kurve läuft an beiden Enden genau in der Richtung der Linie weiter, also ohne Knick. Die beiden Linien
//! und die Kurve werden eine Linie; sie behält Kennung, Tiefe und Werkzeug der zuerst angeklickten. Die beiden Enden
//! derselben Linie schließen die Form. Gerechnet wird mit Knoten wie beim Stift, die Kurve bleibt also mit „Punkte“ änderbar.
//! Form der Kurve: passt ein Kreisbogen, kommt ein Kreisbogen heraus; die Stärke (%) zieht sie enger oder weiter.
use crate::edit;
use crate::editcmd as ec;
use crate::nodeedit as ne;
use crate::project::MM_TO_PX;
use crate::shapes;
use crate::App;
use eframe::egui::{self, Color32, Rect, Response, Stroke};
use serde_json::{json, Value};
use std::collections::BTreeSet;

type P = [f64; 2];

const HOVER: Color32 = Color32::from_rgb(0xff, 0xd0, 0x00);
/// so nah (Bildschirm-Pixel) zählt ein Ende auch ohne die Linie genau zu treffen
const END_PX: f64 = 16.0;
/// Enden, die sich schon treffen (Welt-Pixel)
const TOUCH: f64 = 0.02 * MM_TO_PX;
/// mehr Knoten werden nicht zum Bearbeiten aufgehoben (dann bleiben nur die Punkte)
const MAX_NODES: usize = 300;

#[derive(Default)]
pub struct BlendState {
    /// erstes Ende: Kennung der Form und ob es das hintere Ende ist
    first: Option<(String, bool)>,
    /// Ende unter der Maus und die Vorschau
    end: Option<P>,
    curve: Option<Vec<P>>,
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn len(a: P) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: P) -> Option<P> {
    let l = len(a);
    (l > 1e-6).then(|| [a[0] / l, a[1] / l])
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn xy(v: &Value) -> P {
    [shapes::num(v, "x"), shapes::num(v, "y")]
}
fn pt(p: P) -> Value {
    json!({ "x": p[0], "y": p[1] })
}
fn handle(v: &Value, k: &str) -> Option<P> {
    v.get(k).filter(|h| h.is_object()).map(xy)
}

/// Knoten einer offenen Form; None = hat keine Enden
pub fn nodes_of(s: &Value) -> Option<Vec<Value>> {
    if !ec::is_open_line(s) {
        return None;
    }
    if let Some(b) = s.get("bez").and_then(Value::as_array).filter(|b| b.len() >= 2) {
        return Some(b.clone());
    }
    let pts: Vec<P> = match s.get("type").and_then(Value::as_str) {
        Some("polyline") => s.get("points")?.as_array()?.iter().map(xy).collect(),
        Some(ty) => {
            if let Some(g) = (ty == "arc").then(|| shapes::arc_geometry(s)).flatten() {
                return Some(arc_nodes(&g));
            }
            let a = xy(s);
            vec![a, [a[0] + shapes::num(s, "w"), a[1] + shapes::num(s, "h")]]
        }
        None => return None,
    };
    let mut out: Vec<P> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_none_or(|q| len(sub(p, *q)) > 1e-6) {
            out.push(p);
        }
    }
    (out.len() >= 2).then(|| out.into_iter().map(pt).collect())
}

/// Kreisbogen aus Kurvenstücken von höchstens 45° (Abweichung weit unter einem tausendstel Millimeter)
fn arc_nodes(g: &shapes::ArcGeo) -> Vec<Value> {
    let n = (g.sweep.abs() / std::f64::consts::FRAC_PI_4).ceil().max(1.0) as usize;
    let step = g.sweep / n as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * g.r;
    (0..=n)
        .map(|i| {
            let (s, c) = (g.start + step * i as f64).sin_cos();
            let p = [g.cx + g.r * c, g.cy + g.r * s];
            let mut v = pt(p);
            if i > 0 {
                v["hi"] = pt([p[0] + s * k, p[1] - c * k]);
            }
            if i < n {
                v["ho"] = pt([p[0] - s * k, p[1] + c * k]);
            }
            if i > 0 && i < n {
                v["smooth"] = json!(true);
            }
            v
        })
        .collect()
}

/// Linie andersherum
fn reversed(mut n: Vec<Value>) -> Vec<Value> {
    n.reverse();
    for v in &mut n {
        if let Some(o) = v.as_object_mut() {
            let (hi, ho) = (o.shift_remove("hi"), o.shift_remove("ho"));
            if let Some(h) = ho {
                o.insert("hi".into(), h);
            }
            if let Some(h) = hi {
                o.insert("ho".into(), h);
            }
        }
    }
    n
}

/// Richtung, in der die Linie über ihren letzten Knoten hinausläuft
fn out_dir(n: &[Value]) -> Option<P> {
    let last = n.last()?;
    let e = xy(last);
    if let Some(d) = handle(last, "hi").and_then(|h| unit(sub(e, h))) {
        return Some(d);
    }
    n.iter().rev().skip(1).find_map(|q| handle(q, "ho").and_then(|h| unit(sub(e, h))).or_else(|| unit(sub(e, xy(q)))))
}

/// Längen der beiden Griffe. a/b = Enden, ta/tb = Richtungen nach außen
fn reach(a: P, ta: P, b: P, tb: P) -> (f64, f64) {
    let ch = sub(b, a);
    let d = len(ch);
    let cap = 4.0 / 3.0 * d;
    // treffen sich die verlängerten Enden, passt die Kurve in die Ecke, ohne darüber hinauszuschießen
    let det = ta[0] * tb[1] - ta[1] * tb[0];
    if det.abs() > 1e-9 {
        let (u, v) = ((ch[0] * tb[1] - ch[1] * tb[0]) / det, (ch[0] * ta[1] - ch[1] * ta[0]) / det);
        if u > 1e-9 && v > 1e-9 {
            let phi = (-dot(ta, tb)).clamp(-1.0, 1.0).acos();
            let k = if phi < 1e-6 { 2.0 / 3.0 } else { 4.0 / 3.0 * (phi / 4.0).tan() / (phi / 2.0).tan() };
            return ((u * k).min(cap), (v * k).min(cap));
        }
    }
    // sonst nach dem Winkel zur Verbindungslinie (gerade: ein Drittel, Halbkreis: zwei Drittel)
    let one = |c: f64| (2.0 * d / (3.0 * (1.0 + c).max(0.5))).min(cap);
    (one(dot(ta, ch) / d), one(-dot(tb, ch) / d))
}

pub enum Blend {
    /// Enden treffen sich schon
    Touch,
    /// keine offene Linie oder zweimal dasselbe Ende
    Not,
    Done { nodes: Vec<Value>, closed: bool, curve: Vec<P> },
}

/// Linie a (Ende `a_end`) und Linie b (Ende `b_end`) weich verbinden; `same` = beides dieselbe Linie
pub fn blend(a: &Value, a_end: bool, b: &Value, b_end: bool, same: bool, strength: f64) -> Blend {
    let (Some(na), Some(nb)) = (nodes_of(a), nodes_of(b)) else { return Blend::Not };
    if same && a_end == b_end {
        return Blend::Not;
    }
    // beide so drehen, dass das angeklickte Ende hinten liegt
    let mut first = if a_end { na } else { reversed(na) };
    let second = if b_end { nb } else { reversed(nb) };
    let (Some(ta), Some(tb)) = (out_dir(&first), out_dir(&second)) else { return Blend::Not };
    let (pa, pb) = (xy(&first[first.len() - 1]), xy(&second[second.len() - 1]));
    if len(sub(pa, pb)) < TOUCH {
        return Blend::Touch;
    }
    let (ha, hb) = reach(pa, ta, pb, tb);
    let k = strength / 100.0;
    let ca = pt([pa[0] + ta[0] * ha * k, pa[1] + ta[1] * ha * k]);
    let cb = pt([pb[0] + tb[0] * hb * k, pb[1] + tb[1] * hb * k]);
    let smooth = |v: &mut Value| {
        if handle(v, "hi").is_some() && handle(v, "ho").is_some() {
            v["smooth"] = json!(true);
        }
    };
    let n = first.len();
    first[n - 1]["ho"] = ca.clone();
    smooth(&mut first[n - 1]);
    let (mut from, mut to) = (pt(pa), pt(pb));
    from["ho"] = ca;
    to["hi"] = cb.clone();
    let curve = ne::flatten(&[from, to], false);
    if same {
        first[0]["hi"] = cb;
        smooth(&mut first[0]);
    } else {
        let mut rest = reversed(second);
        rest[0]["hi"] = cb;
        smooth(&mut rest[0]);
        first.extend(rest);
    }
    // die zuerst angeklickte Linie behält ihre Laufrichtung
    let nodes = if a_end { first } else { reversed(first) };
    Blend::Done { nodes, closed: same, curve }
}

/// neue Linie aus den Knoten: Eigenschaften und Kennung von `like`
fn shape_of(like: &Value, nodes: Vec<Value>, closed: bool, seed: &mut u64) -> Value {
    let pts: Vec<shapes::Pt> = ne::flatten(&nodes, closed).into_iter().map(|q| shapes::Pt { x: q[0], y: q[1] }).collect();
    let mut s = ec::as_polyline(like, &pts, closed, seed);
    s["id"] = like["id"].clone();
    if nodes.len() <= MAX_NODES {
        s["bez"] = Value::Array(nodes);
    }
    s
}

/// Form i durch das Ergebnis ersetzen, die zweite (wenn es eine gibt) fällt weg
pub fn apply(list: &mut Vec<Value>, sel: &mut BTreeSet<usize>, seed: &mut u64, i: usize, j: usize, nodes: Vec<Value>, closed: bool) {
    let s = shape_of(&list[i], nodes, closed, seed);
    let id = s["id"].clone();
    list[i] = s;
    if i != j {
        list.remove(j);
    }
    ec::select_ids(list, sel, &[id]);
}

/// Ende in der Nähe: (Form, hinteres Ende?, Punkt)
pub fn end_near(list: &[Value], at: P, tol: f64) -> Option<(usize, bool, P)> {
    let mut best: Option<(f64, usize, bool, P)> = None;
    for (i, s) in list.iter().enumerate().filter(|(_, s)| ec::is_open_line(s) && !crate::drawlayers::frozen(s)) {
        for (back, p) in ends_of(s) {
            let d = len(sub(p, at));
            // bei Gleichstand gewinnt die zuletzt gezeichnete
            if d <= tol && best.is_none_or(|b| d <= b.0) {
                best = Some((d, i, back, p));
            }
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}

/// vorderes und hinteres Ende, ohne alle Knoten zu bauen (läuft bei jeder Mausbewegung über alle Formen)
fn ends_of(s: &Value) -> Vec<(bool, P)> {
    if s.get("type").and_then(Value::as_str) == Some("polyline") {
        let Some(p) = s.get("points").and_then(Value::as_array).filter(|p| p.len() >= 2) else { return vec![] };
        return vec![(false, xy(&p[0])), (true, xy(&p[p.len() - 1]))];
    }
    let a = xy(s);
    vec![(false, a), (true, [a[0] + shapes::num(s, "w"), a[1] + shapes::num(s, "h")])]
}

impl App {
    /// Ende unter der Maus: nah an einem Ende, sonst das nähere Ende der Linie unter der Maus
    fn blend_pick(&self, w: P) -> Option<(usize, bool, P)> {
        let list = self.project.shapes();
        end_near(list, w, self.screen_dist(END_PX)).or_else(|| {
            let i = edit::hit(&self.project, w[0], w[1], self.screen_dist(6.0))?;
            if !ec::is_open_line(&list[i]) {
                return None;
            }
            let (back, p) = ends_of(&list[i]).into_iter().min_by(|a, b| len(sub(a.1, w)).total_cmp(&len(sub(b.1, w))))?;
            Some((i, back, p))
        })
    }

    /// das gemerkte erste Ende; weg, wenn es die Linie nicht mehr gibt (Rückgängig, Löschen, anderes Bett)
    fn blend_first(&mut self) -> Option<(usize, bool, P)> {
        let (id, back) = self.cv.blend.first.clone()?;
        let list = self.project.shapes();
        let i = list.iter().position(|s| s["id"] == id.as_str() && ec::is_open_line(s));
        let end = i.and_then(|i| ends_of(&list[i]).into_iter().find(|e| e.0 == back).map(|e| (i, back, e.1)));
        if end.is_none() {
            self.cv.blend.first = None;
        }
        end
    }

    pub fn blend_input(&mut self, resp: &Response, w: P) {
        let hit = self.blend_pick(w);
        let first = self.blend_first();
        self.cv.blend.end = hit.map(|h| h.2);
        self.cv.blend.curve = None;
        let strength = self.dt.opts.blend_strength;
        let both = first.zip(hit).map(|(a, b)| {
            let l = self.project.shapes();
            (a.0, b.0, blend(&l[a.0], a.1, &l[b.0], b.1, a.0 == b.0, strength))
        });
        if let Some((_, _, Blend::Done { curve, .. })) = &both {
            self.cv.blend.curve = Some(curve.clone());
        }
        if !resp.clicked_by(egui::PointerButton::Primary) {
            return;
        }
        let Some(h) = hit else {
            if edit::hit(&self.project, w[0], w[1], self.screen_dist(6.0)).is_some() {
                let m = self.tx.t("blend.closed");
                self.log(m);
            }
            return;
        };
        match both {
            None => {
                self.cv.blend.first = self.project.shapes()[h.0]["id"].as_str().map(|id| (id.to_string(), h.1));
            }
            // dasselbe Ende noch einmal: abwählen
            Some((_, _, Blend::Not)) => self.cv.blend.first = None,
            Some((_, _, Blend::Touch)) => {
                let m = self.tx.t("blend.touch");
                self.log(m);
            }
            Some((i, j, Blend::Done { nodes, closed, .. })) => {
                self.ed.change(&mut self.project, |list, sel, seed| apply(list, sel, seed, i, j, nodes, closed));
                self.cv.blend = BlendState::default();
                self.refresh(false);
                let m = self.tx.t(if closed { "blend.doneClosed" } else { "blend.done" });
                self.log(m);
            }
        }
    }

    /// Maus weg von der Zeichenfläche: Vorschau weg, das erste Ende bleibt
    pub fn blend_leave(&mut self) {
        self.cv.blend.end = None;
        self.cv.blend.curve = None;
    }

    pub fn blend_overlay(&self, p: &egui::Painter, vr: Rect) {
        let scr = |q: P| self.view.to_screen(vr, q[0] as f32, q[1] as f32);
        let b = &self.cv.blend;
        if let Some(c) = &b.curve {
            p.add(egui::Shape::line(c.iter().map(|q| scr(*q)).collect(), Stroke::new(2.5, HOVER)));
        }
        if let Some((id, back)) = &b.first {
            let s = self.project.shapes().iter().find(|s| s["id"] == id.as_str());
            if let Some(e) = s.and_then(|s| ends_of(s).into_iter().find(|e| e.0 == *back)) {
                p.circle_filled(scr(e.1), 5.0, HOVER);
            }
        }
        if let Some(e) = b.end {
            p.circle_stroke(scr(e), 6.0, Stroke::new(2.0, HOVER));
        }
    }

    /// Escape: erstes Ende vergessen
    pub fn blend_escape(&mut self) -> bool {
        let on = self.cv.blend.first.is_some();
        self.cv.blend = BlendState::default();
        on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} / {b}");
    }
    fn line(id: &str, pts: &[P]) -> Value {
        let mut seed = 7;
        let p: Vec<shapes::Pt> = pts.iter().map(|q| shapes::Pt { x: q[0], y: q[1] }).collect();
        let mut s = edit::polyline(&mut seed, &p, false, "on-line");
        s["id"] = json!(id);
        s
    }
    fn done(b: Blend) -> (Vec<Value>, bool, Vec<P>) {
        match b {
            Blend::Done { nodes, closed, curve } => (nodes, closed, curve),
            Blend::Touch => panic!("touch"),
            Blend::Not => panic!("not"),
        }
    }

    #[test]
    fn a_corner_becomes_a_quarter_circle() {
        // waagrecht bis (50, 0), senkrecht ab (100, 50): Kreis um (50, 50) mit Radius 50
        let (a, b) = (line("a", &[[0.0, 0.0], [50.0, 0.0]]), line("b", &[[100.0, 50.0], [100.0, 90.0]]));
        let (nodes, closed, curve) = done(blend(&a, true, &b, false, false, 100.0));
        assert!(!closed && nodes.len() == 4);
        for q in &curve {
            near(len(sub(*q, [50.0, 50.0])), 50.0, 0.05);
        }
        assert_eq!((xy(&nodes[0]), xy(&nodes[3])), ([0.0, 0.0], [100.0, 90.0]));
    }

    #[test]
    fn parallel_ends_become_a_half_circle_and_a_gap_a_straight_line() {
        let (a, b) = (line("a", &[[0.0, 0.0], [50.0, 0.0]]), line("b", &[[0.0, 40.0], [50.0, 40.0]]));
        for q in done(blend(&a, true, &b, true, false, 100.0)).2 {
            near(len(sub(q, [50.0, 20.0])), 20.0, 0.4);
        }
        let c = line("c", &[[80.0, 0.0], [120.0, 0.0]]);
        assert!(done(blend(&a, true, &c, false, false, 100.0)).2.iter().all(|q| q[1].abs() < 1e-9));
    }

    #[test]
    fn no_kink_for_any_kind_of_line() {
        let mut arc = json!({ "id": "b", "type": "arc", "x": 100.0, "y": 60.0, "w": 40.0, "h": 40.0, "millingMode": "on-line" });
        (arc["midX"], arc["midY"]) = (json!(128.284271), json!(71.715729));
        let lin = json!({ "id": "l", "type": "line", "x": -30.0, "y": 150.0, "w": 20.0, "h": -35.0 });
        let pen = {
            let mut s = line("p", &[[0.0, 0.0], [30.0, 10.0]]);
            s["bez"] = json!([{ "x": 0, "y": 0, "ho": { "x": 10, "y": 0 } }, { "x": 30, "y": 10, "hi": { "x": 20, "y": 25 } }]);
            s
        };
        let all = [arc, lin, pen];
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate().filter(|(j, _)| *j != i) {
                for (ea, eb) in [(true, true), (true, false), (false, true), (false, false)] {
                    let (nodes, _, curve) = done(blend(a, ea, b, eb, false, 100.0));
                    let dir = |s: &Value, back: bool| {
                        let n = nodes_of(s).unwrap();
                        out_dir(&if back { n } else { reversed(n) }).unwrap()
                    };
                    // Anfang und Ende der Kurve laufen in der Richtung der Linien (kleine Sehne: fast gleich)
                    let n = curve.len();
                    let k = |x: P, y: P| dot(unit(x).unwrap(), y);
                    assert!(k(sub(curve[1], curve[0]), dir(a, ea)) > 0.98, "{i} {j}");
                    assert!(k(sub(curve[n - 2], curve[n - 1]), dir(b, eb)) > 0.98, "{i} {j}");
                    // Laufrichtung der ersten Linie bleibt
                    let p0 = ends_of(a)[if ea { 0 } else { 1 }].1;
                    let e = if ea { &nodes[0] } else { &nodes[nodes.len() - 1] };
                    assert!(len(sub(xy(e), p0)) < 1e-6);
                }
            }
        }
    }

    #[test]
    fn arc_stays_an_arc() {
        let mut s = json!({ "id": "a", "type": "arc", "x": 50.0, "y": 0.0, "w": -100.0, "h": 0.0 });
        (s["midX"], s["midY"]) = (json!(0.0), json!(50.0));
        let n = nodes_of(&s).unwrap();
        for q in ne::flatten(&n, false) {
            near(len(q), 50.0, 0.001);
            assert!(q[1] > -1e-9);
        }
        assert!(len(sub(xy(&n[n.len() - 1]), [-50.0, 0.0])) < 1e-9);
    }

    #[test]
    fn never_shoots_past_a_lopsided_corner() {
        let (a, b) = (line("a", &[[-50.0, 0.0], [0.0, 0.0]]), line("b", &[[100.0, 20.0], [100.0, 60.0]]));
        for q in done(blend(&a, true, &b, false, false, 100.0)).2 {
            assert!(q[0] <= 100.0 + 1e-9 && q[1] >= -1e-9);
        }
    }

    #[test]
    fn joins_into_one_line_with_the_first_ones_settings() {
        let mut a = line("a", &[[0.0, 0.0], [50.0, 0.0]]);
        (a["toolId"], a["millingDepth"]) = (json!("t1"), json!(-4.0));
        let b = line("b", &[[100.0, 50.0], [100.0, 90.0]]);
        let mut list = vec![b, line("x", &[[0.0, 200.0], [9.0, 200.0]]), a];
        let (nodes, closed, _) = done(blend(&list[2], true, &list[0], false, false, 100.0));
        let (mut sel, mut seed) = (BTreeSet::new(), 3);
        apply(&mut list, &mut sel, &mut seed, 2, 0, nodes, closed);
        assert_eq!(list.len(), 2);
        assert_eq!((&list[1]["id"], &list[1]["toolId"], &list[1]["millingDepth"]), (&json!("a"), &json!("t1"), &json!(-4.0)));
        assert_eq!(list[1]["bez"].as_array().unwrap().len(), 4);
        near(shapes::num(&list[1], "h"), 90.0, 1e-6);
        assert_eq!(sel.into_iter().collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn both_ends_of_one_line_close_it() {
        let u = line("u", &[[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]]);
        let (nodes, closed, _) = done(blend(&u, true, &u, false, true, 100.0));
        assert!(closed && nodes.len() == 4);
        let mut list = vec![u.clone()];
        apply(&mut list, &mut BTreeSet::new(), &mut 3, 0, 0, nodes, closed);
        assert_eq!(list[0]["closed"], json!(true));
        // die Kurve wölbt sich nach links
        near(shapes::num(&list[0], "x"), -20.0, 0.5);
        assert!(matches!(blend(&u, true, &u, true, true, 100.0), Blend::Not));
    }

    #[test]
    fn touching_and_closed_shapes_are_refused() {
        let (a, b) = (line("a", &[[0.0, 0.0], [50.0, 0.0]]), line("b", &[[50.0, 0.0], [50.0, 30.0]]));
        assert!(matches!(blend(&a, true, &b, false, false, 100.0), Blend::Touch));
        let mut c = b.clone();
        c["closed"] = json!(true);
        assert!(matches!(blend(&a, true, &c, false, false, 100.0), Blend::Not));
        assert_eq!(end_near(&[a, c], [48.0, 1.0], 5.0).map(|e| (e.0, e.1)), Some((0, true)));
    }

    #[test]
    fn strength_moves_the_curve() {
        let (a, b) = (line("a", &[[0.0, 0.0], [50.0, 0.0]]), line("b", &[[0.0, 40.0], [50.0, 40.0]]));
        let far = |k: f64| done(blend(&a, true, &b, true, false, k)).2.iter().map(|q| q[0]).fold(0.0, f64::max);
        assert!(far(50.0) < far(100.0) && far(100.0) < far(200.0));
    }
}
