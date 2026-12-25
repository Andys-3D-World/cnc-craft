//! KURVEN-WERKZEUGE WIE IN DER APP: Stutzen, Verlängern, Ecke (Maus-Teil wie src-ui/trimtool.rs und cornertool.rs,
//! Formen wie piecesFromSpans in src/editor/trim.ts; gerechnet mit trim.rs und snapgeom.rs der App).
//! Kurve zeichnen (Stift) und Punkte bearbeiten stehen in nodeedit.rs.
//!
//!  Stutzen     Klick auf ein Linienstück: es fällt bis zu den nächsten Schnittpunkten weg (gelb = was wegfällt).
//!              Begrenzt durch die Auswahl, wenn etwas ausgewählt ist, sonst durch alle Formen.
//!  Verlängern  Klick nahe am Ende einer offenen Linie: das Ende läuft geradeaus bis zur nächsten Form.
//!  Ecke        Klick auf eine Ecke: nur diese wird verrundet (oder gefast), Größe in der Werkzeugleiste.
//! Jeder Klick, der etwas ändert, ist ein Rückgängig-Schritt.
use crate::drawtools;
use crate::edit::{self, Tool};
use crate::gcodesim::hypot2;
use crate::jsmath;
use crate::nodeedit::NodeState;
use crate::project::MM_TO_PX;
use crate::shapes;
use crate::snapgeom;
use crate::trim;
use crate::App;
use eframe::egui::{self, Color32, Pos2, Rect, Response, Stroke};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Ecke: so nah (Bildschirm-Pixel) muss die Maus an der Ecke sein (CORNER_PX in cornertool.rs)
const CORNER_PX: f64 = 14.0;
/// so weit sucht „Verlängern“ (Welt-Pixel)
const MAX_REACH: f64 = 1e6;
/// Eigenschaften, die die Teilstücke von der Ausgangsform übernehmen (KEEP in trim.ts)
const KEEP: [&str; 6] = ["toolId", "laserLayerId", "plasmaCutId", "millingDepth", "source", "groupId"];
/// Gelb: was wegfällt bzw. neu entsteht (wie in der App)
const HOVER: Color32 = Color32::from_rgb(0xff, 0xd0, 0x00);

#[derive(Default)]
pub struct CurveState {
    /// Stutzen: was beim Klick wegfällt
    removed: Option<Vec<[f64; 2]>>,
    /// Ecke unter der Maus und die neue Rundung/Fase
    corner: Option<[f64; 2]>,
    piece: Option<Vec<[f64; 2]>>,
    /// Verlängern: vom Ende bis zum Ziel
    ext: Option<([f64; 2], [f64; 2])>,
    /// weiche Kurve zwischen zwei Enden (blendcurve.rs)
    pub blend: crate::blendcurve::BlendState,
    /// Kurve zeichnen und Punkte bearbeiten
    pub node: NodeState,
}

fn tp(p: shapes::Pt) -> trim::Pt {
    trim::Pt { x: p.x, y: p.y }
}
fn ptj(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}

// --------------------------------------------------------------------- Stutzen

/// Kontur, die gestutzt wird (trimTargetPath in trim.ts)
pub fn trim_target(s: &Value) -> Option<trim::Path> {
    let raw = shapes::shape_to_paths(s).into_iter().next()?;
    if raw.pts.len() < 2 {
        return None;
    }
    Some(trim::normalize_path(&trim::Path { pts: raw.pts.into_iter().map(tp).collect(), closed: raw.closed }, trim::TRIM_EPS))
}

/// Begrenzende Konturen: die Auswahl, wenn etwas ausgewählt ist, sonst alle Formen – ohne die Ziel-Form selbst
pub fn trim_cutters(list: &[Value], at: usize, sel: &BTreeSet<usize>) -> Vec<trim::Path> {
    let mut out = Vec::new();
    for (i, s) in list.iter().enumerate() {
        if i == at || (!sel.is_empty() && !sel.contains(&i)) || crate::project::not_shown(s) {
            continue;
        }
        for p in shapes::shape_to_paths(s) {
            out.push(trim::Path { pts: p.pts.into_iter().map(tp).collect(), closed: p.closed });
        }
    }
    out
}

/// Ein Klick: (was wegfällt, was bleibt); None = kein Schnittpunkt begrenzt das Stück
pub fn trim_at(path: &trim::Path, cutters: &[trim::Path], at: [f64; 2]) -> Option<(Vec<trim::Pt>, Vec<trim::Span>)> {
    let cuts = trim::intersections(path, cutters, trim::TRIM_EPS);
    let len = trim::path_length(path);
    let (s, _) = trim::nearest_station(path, trim::Pt { x: at[0], y: at[1] });
    let span = trim::trim_span(len, path.closed, &cuts, s)?;
    Some((trim::slice_path(path, span), trim::remaining_spans(len, path.closed, span, trim::TRIM_EPS)))
}

/// Eine Form → Teilstücke als neue Formen (piecesFromSpans in trim.ts). Bogen und Kreis geben echte Bögen zurück
pub fn pieces_from_spans(seed: &mut u64, shape: &Value, path: &trim::Path, spans: &[trim::Span]) -> Vec<Value> {
    let len = trim::path_length(path);
    let ty = shape.get("type").and_then(Value::as_str).unwrap_or("");
    let closed = shapes::truthy(shape.get("closed"));
    // aus geschlossenen Formen wird eine offene Kontur: außen/innen ergibt dann keinen Sinn mehr
    let was_open = ty == "line" || ty == "arc" || (ty == "polyline" && !closed);
    let own = shape.get("millingMode").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("on-line");
    let mode = if was_open { own } else { "on-line" };
    let with_props = |mut s: Value| {
        if let Some(o) = s.as_object_mut() {
            for k in KEEP {
                if let Some(v) = shape.get(k) {
                    o.insert(k.into(), v.clone());
                }
            }
            o.insert("millingMode".into(), json!(mode));
        }
        s
    };
    let g = if ty == "arc" { shapes::arc_geometry(shape) } else { None };
    let mut out = Vec::new();
    for sp in spans {
        if sp.to - sp.from <= trim::TRIM_EPS {
            continue;
        }
        if let Some(g) = g {
            let at = |f: f64| {
                let a = g.start + g.sweep * f;
                [g.cx + g.r * jsmath::cos(a), g.cy + g.r * jsmath::sin(a)]
            };
            let (a, b, m) = (at(sp.from / len), at(sp.to / len), at((sp.from + sp.to) / 2.0 / len));
            out.push(with_props(drawtools::arc(seed, a, b, m)));
        } else if ty == "circle" {
            // die Kreis-Kontur beginnt bei 0° und läuft gegen den Uhrzeigersinn
            let r = shapes::num(shape, "w").abs();
            let (cx, cy) = (shapes::num(shape, "x"), shapes::num(shape, "y"));
            let at = |st: f64| {
                let a = (st / len) * 2.0 * std::f64::consts::PI;
                [cx + r * jsmath::cos(a), cy + r * jsmath::sin(a)]
            };
            let (a, b, m) = (at(sp.from), at(sp.to), at((sp.from + sp.to) / 2.0));
            out.push(with_props(drawtools::arc(seed, a, b, m)));
        } else {
            let pts: Vec<shapes::Pt> = trim::slice_path(path, *sp).into_iter().map(|q| shapes::Pt { x: q.x, y: q.y }).collect();
            if pts.len() >= 2 {
                out.push(with_props(edit::polyline(seed, &pts, false, mode)));
            }
        }
    }
    out
}

// --------------------------------------------------------------------- Ecke

/// Punkte einer Form als Polylinie (Rechteck: seine Ecken), None = keine Ecken (Kreis, Bogen, Text, Bild)
pub fn corner_points(s: &Value) -> Option<(Vec<snapgeom::Pt>, bool)> {
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    if s.get("textData").is_some_and(|t| !t.is_null()) || ty == "image" {
        return None;
    }
    if ty == "polyline" {
        let pts = s.get("points").and_then(Value::as_array)?;
        if pts.len() >= 3 {
            return Some((pts.iter().map(|q| snapgeom::Pt { x: shapes::num(q, "x"), y: shapes::num(q, "y") }).collect(), shapes::truthy(s.get("closed"))));
        }
    }
    if ty == "rect" {
        let (x, y, w, h) = (shapes::num(s, "x"), shapes::num(s, "y"), shapes::num(s, "w"), shapes::num(s, "h"));
        let pts = shapes::make_rect_points(x, y, x + w, y + h, 0.0);
        return Some((pts.into_iter().map(|q| snapgeom::Pt { x: q.x, y: q.y }).collect(), true));
    }
    None
}

/// Ecke i der Form mit dem Ergebnis (neue Punkte) setzen, wie corner_click in cornertool.rs
pub fn apply_corner(s: &mut Value, pts: &[snapgeom::Pt]) {
    if s.get("type").and_then(Value::as_str) == Some("rect") {
        shapes::convert_to_polyline(s);
    }
    if let Some(o) = s.as_object_mut() {
        o.insert("points".into(), Value::Array(pts.iter().map(|q| ptj(q.x, q.y)).collect()));
        o.shift_remove("bez"); // Kurven-Knoten passen nicht mehr zu den neuen Punkten
        o.shift_remove("tabPts"); // selbst gesetzte Stege hängen an der alten Kontur
        if o.get("tabMode").and_then(Value::as_str) == Some("manual") {
            o.insert("tabMode".into(), json!("auto"));
        }
    }
    shapes::update_polyline_bounds(s);
}

// --------------------------------------------------------------------- Verlängern

pub enum End {
    Nothing,
    /// Grund: "curve" oder "closed"
    Not(&'static str),
    Line { pts: Vec<snapgeom::Pt>, at_end: bool, targets: Vec<snapgeom::Prim> },
}

/// das Ende unter der Maus und die möglichen Ziele (pick_end in cornertool.rs)
pub fn pick_end(list: &[Value], i: usize, at: [f64; 2]) -> End {
    let Some(hit) = list.get(i) else { return End::Nothing };
    let ty = hit.get("type").and_then(Value::as_str).unwrap_or("");
    let is_poly = ty == "polyline";
    let has_bez = hit.get("bez").is_some_and(|b| shapes::truthy(Some(b)));
    let sp = |x: f64, y: f64| snapgeom::Pt { x, y };
    let pts: Vec<snapgeom::Pt> = if ty == "line" {
        let (x, y) = (shapes::num(hit, "x"), shapes::num(hit, "y"));
        vec![sp(x, y), sp(x + shapes::num(hit, "w"), y + shapes::num(hit, "h"))]
    } else {
        let p = hit.get("points").and_then(Value::as_array);
        match p {
            Some(p) if is_poly && !shapes::truthy(hit.get("closed")) && p.len() >= 2 && !has_bez => {
                p.iter().map(|q| sp(shapes::num(q, "x"), shapes::num(q, "y"))).collect()
            }
            _ => return End::Not(if is_poly && has_bez { "curve" } else { "closed" }),
        }
    };
    let n = pts.len();
    let (a, b) = (pts[0], pts[n - 1]);
    let at_end = hypot2(at[0] - a.x, at[1] - a.y) > hypot2(at[0] - b.x, at[1] - b.y);
    let id = hit.get("id").and_then(Value::as_str).unwrap_or("");
    // andere Formen in jeder Entfernung; von der Linie selbst alle Stücke außer dem am Ende
    let mut targets = drawtools::prims_near(list, at, f64::INFINITY, &[id], 4000);
    if ty != "line" {
        let own = if at_end { n - 2 } else { 0 };
        for j in 0..n - 1 {
            if j != own {
                targets.push(snapgeom::Prim::Seg { a: pts[j], b: pts[j + 1], id: id.to_string() });
            }
        }
    }
    End::Line { pts, at_end, targets }
}

/// Ende der Form i auf `to` setzen (extend_click in cornertool.rs)
pub fn apply_extend(s: &mut Value, at_end: bool, to: snapgeom::Pt) {
    if s.get("type").and_then(Value::as_str) == Some("line") {
        let (x, y, w, h) = (shapes::num(s, "x"), shapes::num(s, "y"), shapes::num(s, "w"), shapes::num(s, "h"));
        let o = s.as_object_mut().unwrap();
        if at_end {
            o.insert("w".into(), json!(to.x - x));
            o.insert("h".into(), json!(to.y - y));
        } else {
            o.insert("x".into(), json!(to.x));
            o.insert("y".into(), json!(to.y));
            o.insert("w".into(), json!(x + w - to.x));
            o.insert("h".into(), json!(y + h - to.y));
        }
        return;
    }
    if let Some(o) = s.as_object_mut() {
        if let Some(p) = o.get_mut("points").and_then(Value::as_array_mut) {
            let k = if at_end { p.len() - 1 } else { 0 };
            p[k] = ptj(to.x, to.y);
        }
        o.shift_remove("tabPts");
    }
    shapes::update_polyline_bounds(s);
}

/// "12.70 mm" / "0.5000 in" (fmtLenU in units.ts)
pub fn fmt_len_u(mm: f64) -> String {
    crate::unitfld::fmt_len_u(mm, 2.0)
}

impl App {
    fn cv_hit(&self, w: [f64; 2], px: f64) -> Option<usize> {
        edit::hit(&self.project, w[0], w[1], self.screen_dist(px))
    }

    /// Maus auf der Zeichenfläche bei Stift, Punkte, Stutzen, Verlängern, Ecke
    pub fn cv_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) {
        let tool = self.ed.tool;
        if matches!(tool, Tool::Pen | Tool::Node) {
            self.ne_input(ui, resp, vr);
            return;
        }
        let Some(pos) = resp.hover_pos() else {
            self.cv.removed = None;
            self.cv.corner = None;
            self.cv.piece = None;
            self.cv.ext = None;
            self.blend_leave();
            return;
        };
        let w = self.view.to_world(vr, pos);
        if tool == Tool::Blend {
            self.blend_input(resp, w);
            return;
        }
        match tool {
            Tool::Trim => self.trim_move(w),
            Tool::Corner => self.corner_move(w),
            Tool::Extend => self.extend_move(w),
            _ => {}
        }
        if resp.clicked_by(egui::PointerButton::Primary) {
            match tool {
                Tool::Trim => self.trim_click(w),
                Tool::Corner => self.corner_click(w),
                Tool::Extend => self.extend_click(w),
                _ => {}
            }
        }
    }

    fn trim_move(&mut self, w: [f64; 2]) {
        self.cv.removed = None;
        let Some(i) = self.cv_hit(w, 6.0) else { return };
        let list = self.project.shapes();
        if list[i].get("type").and_then(Value::as_str) == Some("image") {
            return;
        }
        let Some(path) = trim_target(&list[i]) else { return };
        let cutters = trim_cutters(list, i, &self.ed.sel);
        if let Some((removed, _)) = trim_at(&path, &cutters, w) {
            self.cv.removed = Some(removed.iter().map(|q| [q.x, q.y]).collect());
        }
    }

    fn trim_click(&mut self, w: [f64; 2]) {
        let Some(i) = self.cv_hit(w, 6.0) else { return };
        let list = self.project.shapes();
        if list[i].get("type").and_then(Value::as_str) == Some("image") {
            let m = self.tx.t("trim.noImage");
            self.log(m);
            return;
        }
        let Some(path) = trim_target(&list[i]) else { return };
        let cutters = trim_cutters(list, i, &self.ed.sel);
        let Some((_, remaining)) = trim_at(&path, &cutters, w) else {
            let m = self.tx.t("trim.noCut");
            self.log(m);
            return;
        };
        let shape = list[i].clone();
        let mut n = 0;
        self.ed.change(&mut self.project, |shapes, sel, seed| {
            let pieces = pieces_from_spans(seed, &shape, &path, &remaining);
            n = pieces.len();
            // Teilstücke bleiben in der Reihenfolge an der alten Stelle
            shapes.splice(i..i + 1, pieces);
            *sel = sel.iter().filter(|&&k| k != i).map(|&k| if k > i { k + n - 1 } else { k }).collect();
        });
        self.cv.removed = None;
        self.refresh(false);
        let m = self.tx.tv("trim.done", &[("n", n.to_string())]);
        self.log(m);
    }

    /// Ecke unter der Maus: (Form, Ecke, Ergebnis)
    fn corner_pick(&self, w: [f64; 2]) -> Option<(usize, snapgeom::Pt, snapgeom::CornerResult)> {
        let i = self.cv_hit(w, CORNER_PX)?;
        let (pts, closed) = corner_points(&self.project.shapes()[i])?;
        let k = snapgeom::nearest_corner(&pts, closed, snapgeom::Pt { x: w[0], y: w[1] }, self.screen_dist(CORNER_PX));
        if k < 0.0 {
            return None;
        }
        let o = &self.dt.opts;
        let res = snapgeom::fillet_corner(&pts, closed, k, o.corner_size * MM_TO_PX, o.corner_chamfer, 0.01 * MM_TO_PX);
        Some((i, pts[k as usize], res))
    }

    fn corner_move(&mut self, w: [f64; 2]) {
        self.cv.corner = None;
        self.cv.piece = None;
        if let Some((_, c, res)) = self.corner_pick(w) {
            self.cv.corner = Some([c.x, c.y]);
            if res.error.is_none() {
                self.cv.piece = res.arc.map(|a| a.iter().map(|q| [q.x, q.y]).collect());
            }
        }
    }

    fn corner_click(&mut self, w: [f64; 2]) {
        let Some((i, _, res)) = self.corner_pick(w) else {
            let m = self.tx.t("corner.none");
            self.log(m);
            return;
        };
        let size = fmt_len_u(self.dt.opts.corner_size);
        match res.error {
            Some("tooBig") => {
                let m = self.tx.tv("corner.tooBig", &[("r", size)]);
                self.log(m);
                return;
            }
            Some(_) => {
                let m = self.tx.t("corner.straight");
                self.log(m);
                return;
            }
            None => {}
        }
        self.ed.change(&mut self.project, |shapes, _, _| apply_corner(&mut shapes[i], &res.pts));
        self.cv.corner = None;
        self.cv.piece = None;
        self.refresh(false);
        let key = if self.dt.opts.corner_chamfer { "corner.chamfered" } else { "corner.rounded" };
        let m = self.tx.tv(key, &[("r", size)]);
        self.log(m);
    }

    fn extend_move(&mut self, w: [f64; 2]) {
        self.cv.ext = None;
        let Some(i) = self.cv_hit(w, 6.0) else { return };
        if let End::Line { pts, at_end, targets } = pick_end(self.project.shapes(), i, w) {
            if let Some(to) = snapgeom::extend_to(&pts, at_end, &targets, MAX_REACH) {
                let e = if at_end { pts[pts.len() - 1] } else { pts[0] };
                self.cv.ext = Some(([e.x, e.y], [to.x, to.y]));
            }
        }
    }

    fn extend_click(&mut self, w: [f64; 2]) {
        let Some(i) = self.cv_hit(w, 6.0) else { return };
        let (pts, at_end, targets) = match pick_end(self.project.shapes(), i, w) {
            End::Nothing => return,
            End::Not(why) => {
                let m = self.tx.t(if why == "curve" { "extend.curve" } else { "extend.closed" });
                self.log(m);
                return;
            }
            End::Line { pts, at_end, targets } => (pts, at_end, targets),
        };
        let Some(to) = snapgeom::extend_to(&pts, at_end, &targets, MAX_REACH) else {
            let m = self.tx.t("extend.nothing");
            self.log(m);
            return;
        };
        let old = if at_end { pts[pts.len() - 1] } else { pts[0] };
        self.ed.change(&mut self.project, |shapes, _, _| apply_extend(&mut shapes[i], at_end, to));
        self.cv.ext = None;
        self.refresh(false);
        let d = hypot2(to.x - old.x, to.y - old.y) / MM_TO_PX;
        let m = self.tx.tv("extend.done", &[("d", fmt_len_u(d))]);
        self.log(m);
    }

    /// Vorschau und Knoten über der Zeichnung
    pub fn cv_overlay(&self, p: &egui::Painter, vr: Rect) {
        let v = &self.view;
        let scr = |q: [f64; 2]| v.to_screen(vr, q[0] as f32, q[1] as f32);
        let st = Stroke::new(2.5, HOVER);
        let line = |pts: &[[f64; 2]]| {
            let s: Vec<Pos2> = pts.iter().map(|q| scr(*q)).collect();
            p.add(egui::Shape::line(s, st));
        };
        match self.ed.tool {
            Tool::Trim => {
                if let Some(r) = &self.cv.removed {
                    line(r);
                }
            }
            Tool::Corner => {
                if let Some(c) = self.cv.corner {
                    p.circle_stroke(scr(c), 5.0, Stroke::new(1.5, HOVER));
                }
                if let Some(pc) = &self.cv.piece {
                    line(pc);
                }
            }
            Tool::Extend => {
                if let Some((a, b)) = self.cv.ext {
                    let s = [scr(a), scr(b)];
                    p.extend(egui::Shape::dashed_line(&s, Stroke::new(1.8, HOVER), 6.0, 4.0));
                    p.circle_filled(s[1], 3.0, HOVER);
                }
            }
            Tool::Blend => self.blend_overlay(p, vr),
            Tool::Pen | Tool::Node => self.ne_overlay(p, vr),
            _ => {}
        }
    }

    /// Taste beim Kurven-Werkzeug (Entf, Enter): true = verbraucht
    pub fn cv_key(&mut self, key: &str) -> bool {
        match self.ed.tool {
            Tool::Pen | Tool::Node => self.ne_key(key),
            _ => false,
        }
    }

    /// Werkzeug wechseln: Laufendes verwerfen
    pub fn cv_cancel(&mut self) {
        self.cv.removed = None;
        self.cv.corner = None;
        self.cv.piece = None;
        self.cv.ext = None;
        self.blend_escape();
        self.ne_cancel();
    }

    /// Escape: true = etwas abgebrochen
    pub fn cv_escape(&mut self) -> bool {
        self.blend_escape() | self.ne_escape()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poly(pts: &[[f64; 2]], closed: bool) -> Value {
        thread_local!(static SEED: std::cell::Cell<u64> = const { std::cell::Cell::new(5) });
        let mut seed = SEED.with(|c| {
            c.set(c.get() + 7);
            c.get()
        });
        let p: Vec<shapes::Pt> = pts.iter().map(|q| shapes::Pt { x: q[0], y: q[1] }).collect();
        edit::polyline(&mut seed, &p, closed, if closed { "outside" } else { "on-line" })
    }

    #[test]
    fn trim_cuts_a_line_between_two_crossings() {
        // waagrechte Linie 0..100, gekreuzt bei x = 30 und x = 70; Klick in der Mitte
        let mut line = poly(&[[0.0, 0.0], [100.0, 0.0]], false);
        line["toolId"] = json!("t1");
        let list = vec![line, poly(&[[30.0, -10.0], [30.0, 10.0]], false), poly(&[[70.0, -10.0], [70.0, 10.0]], false)];
        let path = trim_target(&list[0]).unwrap();
        let cutters = trim_cutters(&list, 0, &BTreeSet::new());
        let (removed, remaining) = trim_at(&path, &cutters, [50.0, 1.0]).unwrap();
        assert_eq!((removed[0].x, removed.last().unwrap().x), (30.0, 70.0));
        let mut seed = 1;
        let pieces = pieces_from_spans(&mut seed, &list[0], &path, &remaining);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0]["points"], json!([{ "x": 0.0, "y": 0.0 }, { "x": 30.0, "y": 0.0 }]));
        assert_eq!(pieces[1]["points"], json!([{ "x": 70.0, "y": 0.0 }, { "x": 100.0, "y": 0.0 }]));
        assert_eq!((pieces[0]["toolId"].as_str(), pieces[0]["millingMode"].as_str()), (Some("t1"), Some("on-line")));
        // mit Auswahl begrenzt nur die Auswahl: nur die Linie bei 30 → das Stück reicht bis zum Ende
        let sel: BTreeSet<usize> = [1].into();
        let (removed, remaining) = trim_at(&path, &trim_cutters(&list, 0, &sel), [50.0, 1.0]).unwrap();
        assert_eq!(removed.last().unwrap().x, 100.0);
        assert_eq!(remaining.len(), 1);
        // ohne Schnittpunkt: nichts
        assert!(trim_at(&path, &[], [50.0, 1.0]).is_none());
    }

    #[test]
    fn trimmed_circle_gives_a_real_arc() {
        let mut seed = 3;
        let c = drawtools::circle(&mut seed, 0.0, 0.0, 50.0, "outside");
        let list = vec![c, poly(&[[-100.0, 0.0], [100.0, 0.0]], false)];
        let path = trim_target(&list[0]).unwrap();
        let (_, remaining) = trim_at(&path, &trim_cutters(&list, 0, &BTreeSet::new()), [0.0, 50.0]).unwrap();
        let pieces = pieces_from_spans(&mut seed, &list[0], &path, &remaining);
        assert_eq!(pieces.len(), 1);
        let a = &pieces[0];
        assert_eq!((a["type"].as_str(), a["millingMode"].as_str()), (Some("arc"), Some("on-line")));
        // unterer Halbkreis bleibt: Mitte bei (0, -50)
        assert!((a["midX"].as_f64().unwrap()).abs() < 1e-6 && (a["midY"].as_f64().unwrap() + 50.0).abs() < 1e-6);
    }

    #[test]
    fn corner_rounds_one_corner_of_a_rect() {
        let mut s = poly(&[[0.0, 0.0], [100.0, 0.0], [100.0, 60.0], [0.0, 60.0]], true);
        s["tabMode"] = json!("manual");
        s["tabPts"] = json!([1]);
        let (pts, closed) = corner_points(&s).unwrap();
        let k = snapgeom::nearest_corner(&pts, closed, snapgeom::Pt { x: 99.0, y: 59.0 }, 5.0);
        assert_eq!(k, 2.0);
        let res = snapgeom::fillet_corner(&pts, closed, k, 6.0, false, 0.02);
        assert!(res.error.is_none());
        apply_corner(&mut s, &res.pts);
        assert!(s["points"].as_array().unwrap().len() > 4);
        assert_eq!(s["tabMode"], json!("auto"));
        assert!(s.get("tabPts").is_none());
        // zu groß für die Kante
        assert_eq!(snapgeom::fillet_corner(&pts, closed, k, 500.0, false, 0.02).error, Some("tooBig"));
        // Kreis hat keine Ecken
        let mut seed = 1;
        assert!(corner_points(&drawtools::circle(&mut seed, 0.0, 0.0, 5.0, "outside")).is_none());
    }

    #[test]
    fn extend_runs_to_the_next_shape() {
        let list = vec![poly(&[[0.0, 0.0], [40.0, 0.0]], false), poly(&[[100.0, -50.0], [100.0, 50.0]], false), poly(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]], true)];
        let End::Line { pts, at_end, targets } = pick_end(&list, 0, [38.0, 0.0]) else { panic!() };
        assert!(at_end);
        let to = snapgeom::extend_to(&pts, at_end, &targets, MAX_REACH).unwrap();
        assert_eq!((to.x, to.y), (100.0, 0.0));
        let mut s = list[0].clone();
        apply_extend(&mut s, at_end, to);
        assert_eq!(s["points"][1], json!({ "x": 100.0, "y": 0.0 }));
        assert_eq!(s["w"].as_f64(), Some(100.0));
        assert!(matches!(pick_end(&list, 2, [5.0, 0.0]), End::Not("closed")));
        assert_eq!(fmt_len_u(30.0), "30.00 mm");
        crate::unitfld::set(true);
        assert_eq!(fmt_len_u(12.7), "0.5000 in");
        crate::unitfld::set(false);
    }
}
