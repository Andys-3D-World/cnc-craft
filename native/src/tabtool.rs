//! HALTESTEGE MIT DER MAUS SETZEN WIE IN DER APP (Werkzeug „tabs“, src-ui/drawtools.rs `place_tab`, src/tabs.ts):
//! Klick auf eine geschlossene Kontur setzt dort einen Steg; ein Klick auf einen vorhandenen Steg (halbe Steglänge +
//! 8 Bildschirm-Punkte) entfernt ihn. Hatte die Form automatische Stege, werden die zuerst als selbst gesetzte übernommen.
//! Die Stellen sind Anteile 0…1 entlang der Kontur (`tabPts`, `tabMode: "manual"`) – dieselben Felder wie in der App,
//! G-Code und Vorschau rechnen damit wie dort. Jeder Klick ist ein Rückgängig-Schritt.
//! Ziehen = ein gerader Strich: überall, wo er eine Kontur kreuzt, die ausgeschnitten wird, entsteht ein Steg (`stroke`).
//! Ein: Knopf „Stege mit der Maus setzen“ im Unter-Reiter „Haltestege“; aus: Knopf nochmal, Escape oder ein anderes Werkzeug.
use crate::edit::{self, Editor, Tool};
use crate::gcodesim::hypot2;
use crate::rpanel::parse_float;
use crate::shapes::{make_ellipse_points, Pt};
use crate::App;
use eframe::egui::{self, Color32, Rect, Response, Stroke};
use serde_json::{json, Value};
use std::cell::Cell;

/// Fangabstand beim Treffen der Form (hitTest(x, y, 10)) und beim Wegklicken eines Stegs (screenDist(8)), Bildschirm-Punkte
const HIT_PX: f64 = 10.0;
const NEAR_PX: f64 = 8.0;
const MARK: Color32 = Color32::from_rgb(0xff, 0x9f, 0x43);

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    /// Strich, der gerade gezogen wird: Anfang und Ende (Welt-Pixel)
    static LINE: Cell<Option<[[f64; 2]; 2]>> = const { Cell::new(None) };
}
pub fn on() -> bool {
    ON.with(Cell::get)
}
pub fn set_on(v: bool) {
    LINE.with(|c| c.set(None));
    ON.with(|c| c.set(v));
}

fn num(s: &Value, k: &str) -> f64 {
    match s.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(t)) => {
            let t = t.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse().unwrap_or(f64::NAN)
            }
        }
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}

/// Kontur der Form in Welt-Pixeln (nur geschlossene Formen) – outline() in tabs.ts
pub fn outline(s: &Value) -> Option<Vec<Pt>> {
    match s.get("type").and_then(Value::as_str) {
        Some("circle") => {
            let w = num(s, "w").abs();
            Some(make_ellipse_points(num(s, "x"), num(s, "y"), w, w))
        }
        Some("polyline") if s.get("closed").and_then(Value::as_bool) == Some(true) => {
            let pts: Vec<Pt> = s.get("points")?.as_array()?.iter().map(|p| Pt { x: num(p, "x"), y: num(p, "y") }).collect();
            (pts.len() >= 3).then_some(pts)
        }
        _ => None,
    }
}
/// Laufende Länge entlang des Rings (geschlossen)
pub fn cumulative(ring: &[Pt]) -> Vec<f64> {
    let mut cum = vec![0.0];
    for i in 1..=ring.len() {
        let (a, b) = (ring[i - 1], ring[i % ring.len()]);
        cum.push(cum[i - 1] + hypot2(b.x - a.x, b.y - a.y));
    }
    cum
}
/// Nächste Stelle auf dem Ring: Länge s und Abstand d
pub fn project(ring: &[Pt], cum: &[f64], p: Pt) -> (f64, f64) {
    let mut best = (0.0, f64::INFINITY);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { 0f64.max(1f64.min(((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) } else { 0.0 };
        let d = hypot2(p.x - (a.x + dx * t), p.y - (a.y + dy * t));
        if d < best.1 {
            best = (cum[i] + l2.sqrt() * t, d);
        }
    }
    best
}
/// Stellen (0…1) der automatischen Stege
pub fn auto_fractions(n: f64) -> Vec<f64> {
    let k = n.max(0.0) as usize;
    (0..k).map(|i| (i as f64 + 0.5) / n).collect()
}
/// `parseFloat(feld)`, nur > 0, sonst `d`
fn field(s: &str, d: f64) -> f64 {
    let v = parse_float(s);
    if v.is_finite() && v > 0.0 {
        v
    } else {
        d
    }
}

/// Klick auf die Form `s` bei `p` (Welt-Pixel): Steg setzen oder entfernen. `near` = 8 Bildschirm-Punkte in Welt-Pixeln,
/// `tab_w`/`tab_h` = Felder „Steglänge“/„Steghöhe“ der Seite. false = keine geschlossene Kontur (nichts geändert)
pub fn place_tab(s: &mut Value, p: [f64; 2], near: f64, tab_w: &str, tab_h: &str) -> bool {
    let Some(ring) = outline(s) else { return false };
    by_hand(s, tab_w, tab_h);
    let cum = cumulative(&ring);
    let l = cum[cum.len() - 1];
    let f = project(&ring, &cum, Pt { x: p[0], y: p[1] }).0 / l;
    let tol = (num(s, "tabLen") * crate::project::MM_TO_PX / 2.0 + near) / l;
    let mut pts: Vec<Value> = s.get("tabPts").and_then(Value::as_array).cloned().unwrap_or_default();
    match pts.iter().position(|x| apart(x, f) <= tol) {
        Some(i) => {
            pts.remove(i);
        }
        None => pts.push(crate::rpanel::jn(f)),
    }
    s["tabPts"] = Value::Array(pts);
    true
}

/// Abstand zweier Stellen auf dem Ring (0 … 0,5)
fn apart(x: &Value, f: f64) -> f64 {
    let d = (num(&json!({ "v": x }), "v") - f).abs();
    d.min(1.0 - d)
}

/// Maße ergänzen und automatische Stege als selbst gesetzte übernehmen
fn by_hand(s: &mut Value, tab_w: &str, tab_h: &str) {
    if !(num(s, "tabLen") > 0.0) {
        s["tabLen"] = crate::rpanel::jn(field(tab_w, 5.0));
    }
    if !(num(s, "tabH") > 0.0) {
        s["tabH"] = crate::rpanel::jn(field(tab_h, 1.5));
    }
    if s.get("tabMode").and_then(Value::as_str) != Some("manual") {
        let tn = num(s, "tabN");
        let tn = if tn == 0.0 || tn.is_nan() { 0.0 } else { tn };
        s["tabPts"] = json!(auto_fractions(crate::jsmath::js_round(tn)).into_iter().map(crate::rpanel::jn).collect::<Vec<_>>());
        s["tabMode"] = json!("manual");
    }
}

/// Stellen (0…1), an denen die Strecke a–b den Ring kreuzt
pub fn crossings(ring: &[Pt], a: [f64; 2], b: [f64; 2]) -> Vec<f64> {
    let cum = cumulative(ring);
    let l = cum[cum.len() - 1];
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let side = |p: &Pt| dx * (p.y - a[1]) - dy * (p.x - a[0]);
    let mut out = vec![];
    if !(l > 0.0) {
        return out;
    }
    for i in 0..ring.len() {
        let (p, q) = (&ring[i], &ring[(i + 1) % ring.len()]);
        let (u, v) = (side(p), side(q));
        // eine Ecke genau auf dem Strich zählt einmal
        if (u >= 0.0) == (v >= 0.0) {
            continue;
        }
        let t = u / (u - v);
        let (x, y) = (p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t);
        let along = ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy);
        if (0.0..=1.0).contains(&along) {
            out.push((cum[i] + (cum[i + 1] - cum[i]) * t) / l);
        }
    }
    out
}

/// Strich a–b über die Form: an jeder Kreuzung ein Steg. Wo schon einer steht (oder zwei übereinander lägen), kommt
/// keiner dazu; entfernt wird nie. Gibt die Zahl der neuen Stege
pub fn stroke(s: &mut Value, a: [f64; 2], b: [f64; 2], near: f64, tab_w: &str, tab_h: &str) -> usize {
    let Some(ring) = outline(s) else { return 0 };
    let hits = crossings(&ring, a, b);
    if hits.is_empty() {
        return 0;
    }
    by_hand(s, tab_w, tab_h);
    let cum = cumulative(&ring);
    let tol = (num(s, "tabLen") * crate::project::MM_TO_PX + near) / cum[cum.len() - 1];
    let mut pts: Vec<Value> = s.get("tabPts").and_then(Value::as_array).cloned().unwrap_or_default();
    let old = pts.len();
    for f in hits {
        if pts.iter().all(|x| apart(x, f) > tol) {
            pts.push(crate::rpanel::jn(f));
        }
    }
    let n = pts.len() - old;
    s["tabPts"] = Value::Array(pts);
    n
}

/// Wird diese Form ausgeschnitten? Fräse: nur außen/innen (sonst zählen Stege nicht); Laser: keine Füll-Ebene
fn cut_out(s: &Value, mode: &str, fill: &[String]) -> bool {
    match mode {
        "mill" => matches!(s["millingMode"].as_str(), Some("outside" | "inside")),
        "laser" => !fill.iter().any(|f| s["laserLayerId"].as_str().unwrap_or("") == f),
        _ => true,
    }
}

/// Stellen der Stege einer Form (selbst gesetzt oder automatisch), als Punkte auf der Kontur
pub fn marks(s: &Value) -> Vec<Pt> {
    let Some(ring) = outline(s) else { return vec![] };
    let fr: Vec<f64> = if s.get("tabMode").and_then(Value::as_str) == Some("manual") {
        s.get("tabPts").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
    } else {
        auto_fractions(crate::jsmath::js_round(num(s, "tabN").max(0.0)))
    };
    let cum = cumulative(&ring);
    let l = cum[cum.len() - 1];
    fr.iter()
        .map(|f| {
            let at = f.rem_euclid(1.0) * l;
            let i = cum.windows(2).position(|w| at <= w[1]).unwrap_or(ring.len() - 1).min(ring.len() - 1);
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let seg = cum[i + 1] - cum[i];
            let t = if seg > 0.0 { (at - cum[i]) / seg } else { 0.0 };
            Pt { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }
        })
        .collect()
}

impl App {
    /// Klicks auf die Zeichenfläche, solange das Werkzeug an ist; true = verbraucht
    pub(crate) fn tab_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) -> bool {
        if !on() {
            return false;
        }
        if self.ed.tool != Tool::Select || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            set_on(false);
            return false;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if self.tab_stroke(ui, resp, vr) || !resp.clicked() {
            return true;
        }
        let Some(pos) = resp.interact_pointer_pos() else { return true };
        let scale = self.view.scale.max(1e-6) as f64;
        let a = self.view.to_world(vr, pos);
        let Some(i) = edit::hit(&self.project, a[0], a[1], HIT_PX / scale) else { return true };
        if outline(&self.project.shapes()[i]).is_none() {
            return true;
        }
        let (tw, th) = crate::rpanel::tab_fields();
        Editor::change(&mut self.ed, &mut self.project, |shapes, sel, _| {
            place_tab(&mut shapes[i], a, NEAR_PX / scale, &tw, &th);
            sel.clear();
            sel.insert(i);
        });
        self.refresh(false);
        true
    }

    /// Strich ziehen; true = der Klick gehört dem Strich
    fn tab_stroke(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) -> bool {
        let left = egui::PointerButton::Primary;
        let at = |p: egui::Pos2| self.view.to_world(vr, p);
        if resp.drag_started_by(left) {
            LINE.with(|c| c.set(ui.input(|i| i.pointer.press_origin()).map(|p| [at(p), at(p)])));
        }
        let Some([a, mut b]) = LINE.with(Cell::get) else { return false };
        if let Some(p) = resp.interact_pointer_pos() {
            b = at(p);
            LINE.with(|c| c.set(Some([a, b])));
        }
        if resp.dragged_by(left) {
            return true;
        }
        LINE.with(|c| c.set(None));
        let near = NEAR_PX / self.view.scale.max(1e-6) as f64;
        self.tab_line(a, b, near);
        true
    }

    pub(crate) fn tab_line(&mut self, a: [f64; 2], b: [f64; 2], near: f64) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        let fill: Vec<String> = if mode == "laser" {
            let (layers, active) = self.rp_layers();
            let fills = |l: &&Value| l["mode"] == "fill";
            // ohne eigene Ebene gilt die Standard-Ebene: dafür steht ""
            let std = layers.get(active.unwrap_or(0)).filter(fills).map(|_| String::new());
            layers.iter().filter(fills).filter_map(|l| l["id"].as_str().map(str::to_string)).chain(std).collect()
        } else {
            vec![]
        };
        let open = crate::drawlayers::open(self.project.shapes());
        let (tw, th) = crate::rpanel::tab_fields();
        let hit = |s: &Value| cut_out(s, &mode, &fill) && outline(s).is_some_and(|r| !crossings(&r, a, b).is_empty());
        let todo: Vec<usize> = open.into_iter().filter(|&i| hit(&self.project.shapes()[i]) && !crate::project::is_keep_out(&self.project.shapes()[i])).collect();
        if todo.is_empty() {
            return self.log(self.tx.t("rp.tabsLineNone"));
        }
        let mut n = 0;
        Editor::change(&mut self.ed, &mut self.project, |shapes, sel, _| {
            sel.clear();
            for &i in &todo {
                n += stroke(&mut shapes[i], a, b, near, &tw, &th);
                sel.insert(i);
            }
        });
        self.log(self.tx.tv("rp.tabsLineDone", &[("n", n.to_string()), ("m", todo.len().to_string())]));
        self.refresh(false);
    }

    /// Stege der ausgewählten Formen als Punkte zeigen, solange das Werkzeug an ist
    pub(crate) fn tab_overlay(&self, p: &egui::Painter, vr: Rect) {
        if !on() || self.a2.mat_view.is_some() {
            return;
        }
        if let Some(l) = LINE.with(Cell::get) {
            let [a, b] = l.map(|q| self.view.to_screen(vr, q[0] as f32, q[1] as f32));
            p.line_segment([a, b], Stroke::new(3.5, Color32::from_black_alpha(120)));
            p.line_segment([a, b], Stroke::new(1.8, MARK));
        }
        for s in self.ed.selected(&self.project) {
            for m in marks(s) {
                let c = self.view.to_screen(vr, m.x as f32, m.y as f32);
                p.circle(c, 4.5, MARK, Stroke::new(1.2, Color32::WHITE));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_sets_and_removes() {
        let mut s = json!({ "id": "c", "type": "circle", "x": 100, "y": 100, "w": 40, "h": 40, "tabN": 2 });
        assert!(place_tab(&mut s, [140.0, 100.0], 4.0, "", "2"));
        assert_eq!(s["tabMode"], json!("manual"));
        assert_eq!(s["tabLen"], json!(5));
        assert_eq!(s["tabH"], json!(2));
        assert_eq!(s["tabPts"].as_array().unwrap().len(), 3);
        // gleiche Stelle nochmal: weg
        assert!(place_tab(&mut s, [140.0, 100.0], 4.0, "", "2"));
        assert_eq!(s["tabPts"].as_array().unwrap().len(), 2);
        let mut open = json!({ "type": "polyline", "closed": false, "points": [{"x": 0, "y": 0}, {"x": 10, "y": 0}] });
        assert!(!place_tab(&mut open, [5.0, 0.0], 4.0, "", ""));
        assert_eq!(marks(&s).len(), 2);
    }

    #[test]
    fn a_stroke_sets_one_tab_per_crossing() {
        let sq = |x: f64| json!({ "type": "polyline", "closed": true, "millingMode": "outside", "points": [{"x": x, "y": 0}, {"x": x + 100.0, "y": 0}, {"x": x + 100.0, "y": 100}, {"x": x, "y": 100}] });
        let mut s = sq(0.0);
        // quer durch: links und rechts je einer, genau in der Mitte der Seiten
        assert_eq!(stroke(&mut s, [-10.0, 50.0], [110.0, 50.0], 4.0, "5", "2"), 2);
        let mut at: Vec<_> = marks(&s).iter().map(|p| (p.x.round(), p.y.round())).collect();
        at.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(at, [(0.0, 50.0), (100.0, 50.0)]);
        // derselbe Strich nochmal: nichts dazu, nichts weg
        assert_eq!(stroke(&mut s, [-10.0, 51.0], [110.0, 51.0], 4.0, "5", "2"), 0);
        assert_eq!(s["tabPts"].as_array().unwrap().len(), 2);
        // endet innen: nur eine Kreuzung; daneben: keine und die Form bleibt unberührt
        let mut s = sq(0.0);
        assert_eq!(stroke(&mut s, [-10.0, 50.0], [50.0, 50.0], 4.0, "", ""), 1);
        let mut s = sq(200.0);
        assert_eq!(stroke(&mut s, [-10.0, 50.0], [110.0, 50.0], 4.0, "", ""), 0);
        assert!(s.get("tabMode").is_none());
        // genau durch zwei Ecken: zwei Stege, nicht vier; automatische Stege bleiben
        let mut s = sq(0.0);
        s["tabN"] = json!(2);
        assert_eq!(stroke(&mut s, [-10.0, -10.0], [110.0, 110.0], 1.0, "5", ""), 2);
        assert_eq!(s["tabPts"].as_array().unwrap().len(), 4);
        assert!(crossings(&outline(&s).unwrap(), [5.0, 5.0], [5.0, 5.0]).is_empty());
        let fill = ["F".to_string()];
        assert!(cut_out(&sq(0.0), "mill", &[]) && !cut_out(&json!({ "millingMode": "pocket" }), "mill", &[]));
        assert!(!cut_out(&json!({ "laserLayerId": "F" }), "laser", &fill) && cut_out(&json!({ "laserLayerId": "C" }), "laser", &fill));
    }

    /// Zwilling: tests/fixtures/tabtool-twins.json aus node native/tests/tabtool-fixtures.ts
    #[test]
    fn same_tabs_and_gcode_as_the_app() {
        use crate::gcode::Job;
        use crate::settings::Settings;
        use crate::texts::Texts;
        use std::collections::HashMap;
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tabtool-twins.json")).expect("tabtool-twins.json – node native/tests/tabtool-fixtures.ts");
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 2);
        let mut bad = vec![];
        for c in &cases {
            let name = c["name"].as_str().unwrap();
            let tx = Texts::new(c["lang"].as_str().unwrap());
            let mut project = crate::project::Project::parse(&c["project"].to_string()).ok().unwrap();
            let mut shapes = project.shapes().to_vec();
            let near = c["near"].as_f64().unwrap();
            for k in c["clicks"].as_array().unwrap() {
                let i = shapes.iter().position(|s| s["id"] == k["id"]).unwrap();
                place_tab(&mut shapes[i], [k["x"].as_f64().unwrap(), k["y"].as_f64().unwrap()], near, c["tabW"].as_str().unwrap(), c["tabH"].as_str().unwrap());
            }
            let norm = |v: &Value| -> Value { serde_json::from_str(&crate::linkedcopies::js_json(v)).unwrap() };
            let after: Vec<Value> = shapes.iter().map(norm).collect();
            let want: Vec<Value> = c["after"].as_array().unwrap().iter().map(norm).collect();
            if after != want {
                let at = after.iter().zip(&want).position(|(a, b)| a != b);
                bad.push(format!("{name}: shapes differ at {at:?}: native {:?} / app {:?}", at.map(|i| &after[i]), at.map(|i| &want[i])));
            }
            *project.shapes_mut() = shapes;
            let map: HashMap<String, String> = serde_json::from_value(c["settings"].clone()).unwrap();
            match (Job { project: &project, settings: &Settings::from_map(map), tx: &tx, grbl: None }).make() {
                Ok(m) => {
                    if m.gcode != c["gcode"].as_str().map(str::to_string) {
                        bad.push(format!("{name}: G-code differs"));
                    }
                }
                Err(r) => bad.push(format!("{name}: refused {r:?}")),
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
