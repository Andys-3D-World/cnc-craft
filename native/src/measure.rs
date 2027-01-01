//! BEMASSUNG WIE IN DER APP: Bemaßung (D) und Linie bemaßen (Maus-Teil, Lösen und Zeichnen wie src-ui/dimtool.rs;
//! gerades Stück, neue Länge und Seite der Maßlinie mit editmath.rs der App). Messen steht in drawtools.rs.
//! Das Werkzeug „Bedingung“ (Skizze, contool.rs der App) steht in contool.rs.
//!
//! Abstandsmaß hängt an der abhängigen Form als „cons“ { axis, ref, rk, ok, value, pos, lastRef, force, center },
//! Größenmaß als „dims“ { axis, pos }, Linienmaß als „lineDims“ { i, j, moves, n, off } – gleiche Felder wie die App,
//! also gleiche Dateien. Wird die Bezugsform verschoben, wandert die abhängige mit (Lösen vor jedem Zeichnen).
//! Maßzahl anklicken = auswählen (Entf löscht), Doppelklick = Wert eingeben. Jede fertige Änderung ist ein Rückgängig-Schritt.
use crate::edit::{self, Tool};
use crate::editmath;
use crate::gcodesim::hypot2;
use crate::livevars;
use crate::project::MM_TO_PX;
use crate::shapes::{self, Bounds};
use crate::trim;
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, Rect, Response, Stroke};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::cell::RefCell;

const BLUE: Color32 = Color32::from_rgb(0x4d, 0xab, 0xf7);
const GREEN: Color32 = Color32::from_rgb(0x34, 0xd1, 0x7b);
const LABEL_BG: Color32 = Color32::from_rgb(0x1b, 0x2a, 0x3a);

/// Maßzahl: welche Art, an welcher Form, welcher Eintrag
#[derive(Clone, Debug, PartialEq)]
pub struct DimRef {
    pub kind: &'static str,
    pub shape_id: String,
    pub idx: usize,
}

struct Label {
    r: Rect,
    rf: DimRef,
}

/// Bezugspunkt einer Form: kx „l/c/r“, ky „b/c/t“ und der Punkt
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    pub id: String,
    pub kx: &'static str,
    pub ky: &'static str,
    pub pt: [f64; 2],
}

#[derive(Default)]
pub struct MeasureState {
    labels: RefCell<Vec<Label>>,
    /// gewählte Maßzahl (Entf löscht)
    pub sel: Option<DimRef>,
    /// Werkzeug Bemaßung: erster und zweiter Punkt, Maus
    a: Option<Anchor>,
    b: Option<Anchor>,
    mouse: [f64; 2],
    /// Linie bemaßen: Stück unter der Maus
    hover: Option<([f64; 2], [f64; 2])>,
    /// offenes Eingabefeld: Maß, Text, Fokus schon gesetzt, danach Hinweis „kreuzt sich“ prüfen
    edit: Option<(DimRef, String, bool)>,
    /// Stand der Formen (und Bett), für den die Bedingungen schon gelöst sind
    solved: Option<(u64, usize)>,
}

fn s_str<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn num(v: &Value, k: &str) -> f64 {
    shapes::num(v, k)
}
fn ax(b: &Bounds, k: &str) -> f64 {
    match k {
        "l" => b.min_x,
        "r" => b.max_x,
        _ => (b.min_x + b.max_x) / 2.0,
    }
}
fn ay(b: &Bounds, k: &str) -> f64 {
    match k {
        "b" => b.min_y,
        "t" => b.max_y,
        _ => (b.min_y + b.max_y) / 2.0,
    }
}
fn anchor(b: &Bounds, axis: &str, k: &str) -> f64 {
    if axis == "x" {
        ax(b, k)
    } else {
        ay(b, k)
    }
}
fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}
fn by_id(list: &[Value], id: &str) -> Option<usize> {
    list.iter().position(|s| s_str(s, "id") == id)
}
fn tp(v: &Value) -> trim::Pt {
    trim::Pt { x: num(v, "x"), y: num(v, "y") }
}

/// wo jede Kennung zuerst steht und was zu jeder Gruppe gehört – beim Lösen ändern sich nur Lagen und Maße
struct Places {
    id: HashMap<String, usize>,
    group: HashMap<String, Vec<usize>>,
}
impl Places {
    fn of(list: &[Value]) -> Places {
        let mut p = Places { id: HashMap::new(), group: HashMap::new() };
        for (i, s) in list.iter().enumerate() {
            p.id.entry(s_str(s, "id").to_string()).or_insert(i);
            let g = s_str(s, "groupId");
            if !g.is_empty() {
                p.group.entry(g.to_string()).or_default().push(i);
            }
        }
        p
    }
}

/// Form samt Gruppe verschieben
fn move_unit(list: &mut [Value], at: &Places, i: usize, dx: f64, dy: f64) {
    match at.group.get(s_str(&list[i], "groupId")) {
        Some(all) => all.iter().for_each(|&k| shapes::translate_shape(&mut list[k], dx, dy)),
        None => shapes::translate_shape(&mut list[i], dx, dy),
    }
}

/// Bedingungen lösen (solve_constraints in dimtool.rs): true = etwas wurde verschoben
pub fn solve(list: &mut [Value]) -> bool {
    let mut changed = false;
    if list.iter().all(|s| arr(s, "cons").is_empty()) {
        return false;
    }
    let at = Places::of(list);
    for _pass in 0..5 {
        let mut moved = false;
        for i in 0..list.len() {
            if arr(&list[i], "cons").is_empty() {
                continue;
            }
            // Bezugsform weg (gelöscht, anderes Bett) oder in derselben Gruppe → Bedingung entfällt
            let sg = s_str(&list[i], "groupId").to_string();
            let own_id = s_str(&list[i], "id").to_string();
            let kept: Vec<Value> = arr(&list[i], "cons")
                .iter()
                .filter(|cn| {
                    let r = s_str(cn, "ref");
                    at.id.get(r).is_some_and(|&k| k != i && s_str(&list[k], "id") != own_id && !(!sg.is_empty() && s_str(&list[k], "groupId") == sg))
                })
                .cloned()
                .collect();
            let mut out = Vec::new();
            for mut cn in kept {
                let r = at.id[s_str(&cn, "ref")];
                let (Some(rb), Some(ob)) = (shapes::shape_bounds(&list[r]), shapes::shape_bounds(&list[i])) else {
                    out.push(cn);
                    continue;
                };
                let axis = s_str(&cn, "axis").to_string();
                let cur = anchor(&rb, &axis, s_str(&cn, "rk"));
                let own = anchor(&ob, &axis, s_str(&cn, "ok"));
                let last = cn.get("lastRef").and_then(Value::as_f64);
                let force = shapes::truthy(cn.get("force"));
                if force || last.is_some_and(|l| (cur - l).abs() > 1e-6) {
                    let d = cur + num(&cn, "value") - own;
                    if d.abs() > 1e-6 {
                        move_unit(list, &at, i, if axis == "x" { d } else { 0.0 }, if axis == "y" { d } else { 0.0 });
                        moved = true;
                    }
                    cn["force"] = json!(false);
                } else {
                    cn["value"] = json!(own - cur); // abhängige Form wurde selbst verschoben → Maß folgt
                }
                cn["lastRef"] = json!(cur);
                out.push(cn);
            }
            if list[i].get("cons") != Some(&Value::Array(out.clone())) {
                list[i]["cons"] = Value::Array(out);
            }
        }
        if !moved {
            break;
        }
        changed = true;
    }
    changed
}

/// nächster der 9 Bezugspunkte (Ecken, Kantenmitten, Mitte)
pub fn nearest_anchor(s: &Value, p: [f64; 2]) -> Option<Anchor> {
    let b = shapes::shape_bounds(s)?;
    let mut best = None;
    let mut bd = f64::INFINITY;
    for kx in ["l", "c", "r"] {
        for ky in ["b", "c", "t"] {
            let (x, y) = (ax(&b, kx), ay(&b, ky));
            let d = hypot2(x - p[0], y - p[1]);
            if d < bd {
                bd = d;
                best = Some(Anchor { id: s_str(s, "id").into(), kx, ky, pt: [x, y] });
            }
        }
    }
    best
}

/// Abstandsmaß: Form b hängt an Form a
pub fn add_distance(list: &mut [Value], a: &Anchor, b: &Anchor, axis: &str, pos: f64) {
    let (Some(ai), Some(bi)) = (by_id(list, &a.id), by_id(list, &b.id)) else { return };
    let (Some(ab), Some(bb)) = (shapes::shape_bounds(&list[ai]), shapes::shape_bounds(&list[bi])) else { return };
    let x = axis == "x";
    let rk = if x { a.kx } else { a.ky };
    let ok = if x { b.kx } else { b.ky };
    let value = anchor(&bb, axis, ok) - anchor(&ab, axis, rk);
    let cn = json!({ "axis": axis, "ref": a.id, "rk": rk, "ok": ok, "value": value, "pos": pos });
    let mut l: Vec<Value> = arr(&list[bi], "cons").iter().filter(|q| !(s_str(q, "ref") == a.id && s_str(q, "axis") == axis)).cloned().collect();
    l.push(cn);
    list[bi]["cons"] = Value::Array(l);
}

pub fn add_size(s: &mut Value, axis: &str, pos: f64) {
    let mut l: Vec<Value> = arr(s, "dims").iter().filter(|d| s_str(d, "axis") != axis).cloned().collect();
    l.push(json!({ "axis": axis, "pos": pos }));
    s["dims"] = Value::Array(l);
}

/// Maßzahl in mm: 2 Stellen ohne Nullen am Ende, Komma (fmt in dimtool.rs)
pub fn fmt(px: f64) -> String {
    crate::units::fmt_len_short(px / MM_TO_PX, 2.0, crate::unitfld::inch()).replacen('.', ",", 1)
}

/// Getippte Maßzahl → mm. `prev` = bisheriger Wert in mm: unverändert gelassen ändert sich auch bei Zoll nichts
pub(crate) fn typed_mm(text: &str, prev: Option<f64>) -> f64 {
    let v = crate::calcnum::eval(text).unwrap_or(f64::NAN);
    if !crate::unitfld::inch() || !v.is_finite() {
        return v;
    }
    let old = prev.map(crate::jsmath::js_num).unwrap_or_default();
    crate::unitfld::from_field(&crate::jsmath::js_num(v), &old).trim().parse().unwrap_or(f64::NAN)
}

/// Maßzahl mit Formel: „= 40“
fn mark(text: String, d: &Value) -> String {
    if d.get(livevars::FX).is_some() {
        format!("= {text}")
    } else {
        text
    }
}

fn points_ok(s: &Value, d: &Value) -> bool {
    if s_str(s, "type") != "polyline" {
        return false;
    }
    let pts = arr(s, "points");
    let ix = |k: &str| d.get(k).and_then(Value::as_u64).map(|v| v as usize);
    d.get("n").and_then(Value::as_u64) == Some(pts.len() as u64) && ix("i").is_some_and(|i| i < pts.len()) && ix("j").is_some_and(|j| j < pts.len())
}

pub fn delete_dim(list: &mut [Value], rf: &DimRef) -> bool {
    let Some(si) = by_id(list, &rf.shape_id) else { return false };
    let s = &mut list[si];
    for (k, field) in [("size", "dims"), ("line", "lineDims")] {
        if rf.kind == k {
            if let Some(a) = s.get_mut(field).and_then(Value::as_array_mut) {
                if rf.idx < a.len() {
                    a.remove(rf.idx);
                }
            }
            return true;
        }
    }
    let list_c = arr(s, "cons").to_vec();
    let Some(cn) = list_c.get(rf.idx) else { return false };
    // „mittig“ besteht aus zwei Bedingungen (x und y) – beide entfernen
    let kept: Vec<Value> = if shapes::truthy(cn.get("center")) {
        let r = s_str(cn, "ref");
        list_c.iter().filter(|q| !(shapes::truthy(q.get("center")) && s_str(q, "ref") == r)).cloned().collect()
    } else {
        list_c.iter().enumerate().filter(|(k, _)| *k != rf.idx).map(|(_, q)| q.clone()).collect()
    };
    s["cons"] = Value::Array(kept);
    true
}

/// Wert einer Maßzahl (mm)
pub fn dim_value(list: &[Value], rf: &DimRef) -> Option<f64> {
    let s = &list[by_id(list, &rf.shape_id)?];
    match rf.kind {
        "line" => {
            let d = arr(s, "lineDims").get(rf.idx)?;
            if !points_ok(s, d) {
                return None;
            }
            let pts = arr(s, "points");
            let (a, b) = (&pts[num(d, "i") as usize], &pts[num(d, "j") as usize]);
            Some(hypot2(num(b, "x") - num(a, "x"), num(b, "y") - num(a, "y")) / MM_TO_PX)
        }
        "cons" => {
            let cn = arr(s, "cons").get(rf.idx)?;
            (!shapes::truthy(cn.get("center"))).then(|| num(cn, "value").abs() / MM_TO_PX)
        }
        _ => {
            let d = arr(s, "dims").get(rf.idx)?;
            let b = shapes::shape_bounds(s)?;
            Some(if s_str(d, "axis") == "x" { b.max_x - b.min_x } else { b.max_y - b.min_y } / MM_TO_PX)
        }
    }
}

fn crossed(pts: &[trim::Pt], closed: bool) -> bool {
    !trim::intersections(&trim::Path { pts: pts.to_vec(), closed }, &[], trim::TRIM_EPS).is_empty()
}

/// Neuen Wert (mm) setzen: Linie → Länge, Abstand → abhängige Form verschieben, Größe → Form skalieren.
/// Ergebnis: (geändert, Linie kreuzt sich jetzt)
pub fn set_dim_value(list: &mut [Value], rf: &DimRef, v: f64) -> (bool, bool) {
    if !(v >= 0.0) {
        return (false, false);
    }
    let Some(si) = by_id(list, &rf.shape_id) else { return (false, false) };
    match rf.kind {
        "line" => {
            let Some(d) = arr(&list[si], "lineDims").get(rf.idx).cloned() else { return (false, false) };
            if !points_ok(&list[si], &d) || v <= 0.0 {
                return (false, false);
            }
            let cur = dim_value(list, rf).unwrap_or(f64::NAN);
            if (cur - v).abs() < 5e-4 {
                return (false, false); // Wert nicht geändert (Feld rundet auf 3 Stellen)
            }
            let s = &mut list[si];
            let closed = shapes::truthy(s.get("closed"));
            let before: Vec<trim::Pt> = arr(s, "points").iter().map(tp).collect();
            let crossed_before = crossed(&before, closed);
            let (i, j, mv) = (num(&d, "i") as usize, num(&d, "j") as usize, num(&d, "moves") as usize);
            let pts = editmath::set_segment_length(&before, closed, i, j, mv, v * MM_TO_PX);
            if pts.len() != before.len() || pts.iter().any(|q| !q.x.is_finite() || !q.y.is_finite()) {
                return (false, false);
            }
            s["points"] = Value::Array(pts.iter().map(|q| json!({ "x": q.x, "y": q.y })).collect());
            if let Some(o) = s.as_object_mut() {
                o.shift_remove("bez");
            }
            shapes::update_polyline_bounds(s);
            (true, !crossed_before && crossed(&pts, closed))
        }
        "cons" => {
            let s = &mut list[si];
            let Some(cn) = s.get_mut("cons").and_then(Value::as_array_mut).and_then(|a| a.get_mut(rf.idx)) else { return (false, false) };
            if shapes::truthy(cn.get("center")) {
                return (false, false);
            }
            let val = num(cn, "value");
            let base = if val != 0.0 && !val.is_nan() { val } else { 1.0 };
            cn["value"] = json!(base.signum() * v * MM_TO_PX); // Richtung bleibt
            cn["force"] = json!(true);
            solve(list);
            (true, false)
        }
        _ => {
            let s = &mut list[si];
            let (Some(d), Some(b)) = (arr(s, "dims").get(rf.idx).cloned(), shapes::shape_bounds(s)) else { return (false, false) };
            let x = s_str(&d, "axis") == "x";
            let cur = if x { b.max_x - b.min_x } else { b.max_y - b.min_y };
            if cur < 1e-6 || v <= 0.0 {
                return (false, false);
            }
            let f = (v * MM_TO_PX) / cur;
            // Kreise bleiben rund, sonst nur in Maß-Richtung; fest bleibt die linke/untere Kante
            let (fx, fy) = if s_str(s, "type") == "circle" { (f, f) } else { (if x { f } else { 1.0 }, if !x { f } else { 1.0 }) };
            shapes::scale_shape(s, b.min_x, b.min_y, fx, fy);
            (true, false)
        }
    }
}

/// Was träfe ein Klick bei „Linie bemaßen“? Err = Grund (curve, text, image); Ok(None) = nichts
pub fn line_dim_pick(s: &Value, at: [f64; 2]) -> Result<Option<([f64; 2], [f64; 2])>, &'static str> {
    let ty = s_str(s, "type");
    if ty == "image" {
        return Err("image");
    }
    if s.get("textData").is_some_and(|t| shapes::truthy(Some(t))) {
        return Err("text");
    }
    if s.get("bez").is_some_and(|b| shapes::truthy(Some(b))) || ty == "arc" {
        return Err("curve");
    }
    let Some(p) = shapes::shape_to_paths(s).into_iter().next() else { return Ok(None) };
    let pts: Vec<trim::Pt> = p.pts.iter().map(|q| trim::Pt { x: q.x, y: q.y }).collect();
    Ok(editmath::pick_segment(&pts, p.closed, trim::Pt { x: at[0], y: at[1] }).map(|(i, j, _, _)| ([pts[i].x, pts[i].y], [pts[j].x, pts[j].y])))
}

/// Maß an der Linie anlegen (oder das vorhandene nehmen); liefert die Maßzahl zum Bearbeiten
pub fn add_line_dim(s: &mut Value, at: [f64; 2], off_px: f64) -> Option<DimRef> {
    let ty = s_str(s, "type");
    if ty == "line" || ty == "rect" {
        shapes::convert_to_polyline(s);
    }
    if s_str(s, "type") != "polyline" {
        return None;
    }
    let closed = shapes::truthy(s.get("closed"));
    let pts: Vec<trim::Pt> = arr(s, "points").iter().map(tp).collect();
    let (i, j, moves, _) = editmath::pick_segment(&pts, closed, trim::Pt { x: at[0], y: at[1] })?;
    let mut kept: Vec<Value> = arr(s, "lineDims").iter().filter(|d| points_ok(s, d)).cloned().collect();
    let sid = s_str(s, "id").to_string();
    if let Some(k) = kept.iter().position(|d| num(d, "i") as usize == i && num(d, "j") as usize == j) {
        kept[k]["moves"] = json!(moves);
        s["lineDims"] = Value::Array(kept);
        return Some(DimRef { kind: "line", shape_id: sid, idx: k });
    }
    let side = editmath::dim_side(&pts, closed);
    kept.push(json!({ "i": i, "j": j, "moves": moves, "n": pts.len(), "off": side * off_px }));
    let idx = kept.len() - 1;
    s["lineDims"] = Value::Array(kept);
    Some(DimRef { kind: "line", shape_id: sid, idx })
}

/// Form für die Bemaßung: Kontur unter der Maus, sonst die kleinste geschlossene Form, in der der Punkt liegt
pub fn pick_for_dim(list: &[Value], p: [f64; 2], hit: Option<usize>) -> Option<usize> {
    if hit.is_some() {
        return hit;
    }
    let mut best = None;
    let mut ba = f64::INFINITY;
    for (i, s) in list.iter().enumerate().filter(|(_, s)| crate::drawlayers::free(s)) {
        let Some(path) = shapes::shape_to_paths(s).into_iter().find(|q| q.closed && q.pts.len() >= 3) else { continue };
        if !shapes::point_in_path(p[0], p[1], &path.pts) {
            continue;
        }
        let a = shapes::path_area(&path.pts).abs();
        if a < ba {
            ba = a;
            best = Some(i);
        }
    }
    best
}

/// Ausrichtung beim Platzieren: Maus eher seitlich der beiden Punkte → senkrechtes Maß. (x?, pos)
pub fn placement(p: [f64; 2], q: [f64; 2], m: [f64; 2]) -> (bool, f64) {
    let out_y = m[1] > p[1].max(q[1]) || m[1] < p[1].min(q[1]);
    let out_x = m[0] > p[0].max(q[0]) || m[0] < p[0].min(q[0]);
    let x = if out_y && !out_x {
        true
    } else if out_x && !out_y {
        false
    } else {
        (q[0] - p[0]).abs() >= (q[1] - p[1]).abs()
    };
    (x, if x { m[1] } else { m[0] })
}

impl App {
    fn ms_change(&mut self, f: impl FnOnce(&mut Vec<Value>)) {
        self.ed.change(&mut self.project, |shapes, _, _| f(shapes));
        self.refresh(false);
    }

    /// Bedingungen und Maße lösen – nur nach einer Änderung an den Formen: das läuft vor jedem Bild
    fn ms_solve(&mut self) {
        let key = |p: &crate::project::Project| Some((p.beds.rev(), p.active));
        if self.ms.solved == key(&self.project) {
            return;
        }
        if self.project.shapes().iter().any(|s| !arr(s, "cons").is_empty()) {
            let before = crate::patterns::has_path(self.project.shapes()).then(|| self.project.shapes().to_vec());
            if solve(self.project.shapes_mut()) {
                self.ed.refresh_patterns(&mut self.project, before.as_deref());
                self.refresh(false);
                // bewegt: im nächsten Bild noch einmal, bis alles steht
                return;
            }
        }
        self.ms.solved = key(&self.project);
    }

    /// Maus auf der Zeichenfläche bei Bemaßung, Linie bemaßen, Bedingung (und Auswahl: Maßzahlen/Zeichen anklicken).
    /// true = verbraucht (die Auswahl soll nichts tun)
    pub fn ms_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect) -> bool {
        // Bedingungen und Maße lösen (in der App vor jedem Zeichnen)
        self.ms_solve();
        if self.ms_edit_field(ui) {
            return true;
        }
        let tool = self.ed.tool;
        let hover = resp.hover_pos();
        let (pressed, dbl) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.button_double_clicked(egui::PointerButton::Primary)));
        let label = hover.and_then(|h| self.ms.labels.borrow().iter().rev().find(|l| l.r.expand(3.0).contains(h)).map(|l| l.rf.clone()));
        // Doppelklick auf eine Maßzahl: Wert eingeben
        if dbl && resp.hovered() {
            if let Some(rf) = label.clone() {
                self.ms.a = None;
                self.ms.b = None;
                self.ms_open_edit(rf);
                return true;
            }
        }
        // Maßzahl angeklickt (Auswahl- oder Bemaßungs-Werkzeug): Maß auswählen (Entf löscht, Doppelklick ändert)
        if pressed && resp.hovered() && matches!(tool, Tool::Select | Tool::Dim | Tool::LineDim) {
            self.ms.sel = label.clone();
            if label.is_some() {
                return true;
            }
        }
        let Some(h) = hover else {
            self.ms.hover = None;
            return false;
        };
        let raw = self.view.to_world(vr, h);
        let tol = self.screen_dist(6.0);
        match tool {
            Tool::Dim => {
                self.ms.mouse = raw;
                if resp.clicked_by(egui::PointerButton::Primary) {
                    self.dim_click(raw, edit::hit(&self.project, raw[0], raw[1], tol));
                }
                true
            }
            Tool::LineDim => {
                let hit = edit::hit(&self.project, raw[0], raw[1], tol);
                self.ms.hover = hit.and_then(|i| line_dim_pick(&self.project.shapes()[i], raw).ok().flatten());
                if resp.clicked_by(egui::PointerButton::Primary) {
                    if let Some(i) = hit {
                        self.line_dim_click(i, raw);
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn dim_click(&mut self, w: [f64; 2], hit0: Option<usize>) {
        let list = self.project.shapes();
        let both = self.ms.a.is_some() && self.ms.b.is_some();
        let hit = if both { hit0 } else { pick_for_dim(list, w, hit0) };
        if self.ms.a.is_none() {
            self.ms.a = hit.and_then(|i| nearest_anchor(&list[i], w));
            return;
        }
        if self.ms.b.is_none() {
            let Some(i) = hit else { return };
            let Some(mut k) = nearest_anchor(&list[i], w) else { return };
            // dieselbe Form: Größenmaß – Ecken als Endpunkte, damit die Vorschau Breite/Höhe zeigt
            let a = self.ms.a.as_mut().unwrap();
            if a.id == k.id {
                if let Some(b) = shapes::shape_bounds(&list[i]) {
                    a.pt = [b.min_x, b.min_y];
                    k.pt = [b.max_x, b.max_y];
                }
            }
            self.ms.b = Some(k);
            return;
        }
        let (a, b) = (self.ms.a.take().unwrap(), self.ms.b.take().unwrap());
        let (x, pos) = placement(a.pt, b.pt, self.ms.mouse);
        let axis = if x { "x" } else { "y" };
        self.ms_change(|list| {
            if a.id == b.id {
                if let Some(i) = by_id(list, &a.id) {
                    add_size(&mut list[i], axis, pos);
                }
            } else {
                add_distance(list, &a, &b, axis, pos);
            }
        });
    }

    fn line_dim_click(&mut self, i: usize, w: [f64; 2]) {
        self.ms.hover = None;
        let off = self.screen_dist(26.0);
        let s = &self.project.shapes()[i];
        if s_str(s, "type") == "circle" {
            let pos = num(s, "y") + num(s, "w").abs() + off;
            let id = s_str(s, "id").to_string();
            let mut idx = 0;
            self.ms_change(|list| {
                add_size(&mut list[i], "x", pos);
                idx = arr(&list[i], "dims").len() - 1;
            });
            self.ms_open_edit(DimRef { kind: "size", shape_id: id, idx });
            return;
        }
        if let Err(why) = line_dim_pick(s, w) {
            let m = self.tx.t(&format!("linedim.no.{why}"));
            self.log(m);
            return;
        }
        let mut rf = None;
        self.ms_change(|list| rf = add_line_dim(&mut list[i], w, off));
        if let Some(rf) = rf {
            self.ms_open_edit(rf);
        }
    }

    fn ms_open_edit(&mut self, rf: DimRef) {
        let Some(v) = dim_value(self.project.shapes(), &rf) else { return };
        let text = crate::jsmath::js_num(crate::jsmath::to_fixed(v, 3).parse::<f64>().unwrap_or(v));
        // mit Formel steht die Formel im Feld (livevars.rs), bei Zoll wird in Zoll getippt (data-unit="mm" in dimtool.rs)
        let text = livevars::of_dim(self.project.shapes(), &rf).unwrap_or_else(|| crate::unitfld::to_field(&text));
        self.ms.edit = Some((rf, text, false));
    }

    /// kleines Eingabefeld über der Maßzahl; true = es ist offen
    fn ms_edit_field(&mut self, ui: &egui::Ui) -> bool {
        let Some((rf, mut text, focused)) = self.ms.edit.take() else { return false };
        let at = self.ms.labels.borrow().iter().find(|l| l.rf == rf).map(|l| pos2(l.r.center().x - 45.0, l.r.min.y - 4.0));
        let at = at.unwrap_or_else(|| ui.max_rect().center());
        let mut done = None;
        egui::Area::new(egui::Id::unique("dim-edit")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
            let r = ui.add(crate::theme::line(&mut text).desired_width(90.0).font(FontId::monospace(12.0)));
            if !focused {
                r.request_focus();
            }
            let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if esc {
                done = Some(false);
            } else if enter || (focused && r.lost_focus()) {
                done = Some(true);
            }
        });
        match done {
            None => {
                self.ms.edit = Some((rf, text, true));
            }
            Some(ok) if ok && livevars::of_dim(self.project.shapes(), &rf).as_deref() == Some(text.trim()) => {}
            Some(ok) => {
                // Formel mit einer Variablen des Projekts: bleibt am Maß stehen und läuft mit
                let vars = livevars::Vars::of(&self.project);
                if ok && vars.is_formula(&text) {
                    let mut r = Ok(());
                    self.ms_change(|list| r = livevars::bind_dim(list, &rf, &vars, &text));
                    if let Err(no) = r {
                        if let Some(v) = self.formula_refused(&no) {
                            self.ms_change(|list| {
                                set_dim_value(list, &rf, v);
                            });
                        }
                    }
                    return true;
                }
                // Rechnungen und Maßnamen wie in jedem Zahlenfeld der App (calcnum.rs)
                let val: f64 = if ok { typed_mm(&text, dim_value(self.project.shapes(), &rf)) } else { f64::NAN };
                if ok && val.is_finite() {
                    let mut crossed = false;
                    self.ms_change(|list| {
                        livevars::unbind_dim(list, &rf);
                        crossed = set_dim_value(list, &rf, val).1;
                        livevars::enforce(list, &vars);
                    });
                    if crossed {
                        let m = self.tx.t("linedim.crossed");
                        self.log(m);
                    }
                }
            }
        }
        true
    }

    /// Maße und Zeichen der Bedingungen über der Zeichnung (immer)
    pub fn ms_overlay(&self, p: &egui::Painter, vr: Rect) {
        let v = &self.view;
        let scr = |x: f64, y: f64| v.to_screen(vr, x as f32, y as f32);
        let mut labels = self.ms.labels.borrow_mut();
        labels.clear();
        let list = self.project.shapes();
        let sel = self.ms.sel.as_ref();
        let font = FontId::proportional(11.0);
        let mut label = |text: &str, at: Pos2, rf: DimRef| {
            let g = p.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
            let w = g.size().x + 8.0;
            let r = Rect::from_center_size(at, vec2(w, 16.0));
            p.rect_filled(r, 0.0, if sel == Some(&rf) { GREEN } else { LABEL_BG });
            p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            labels.push(Label { r, rf });
        };
        let arrows = |pa: Pos2, pb: Pos2, col: Color32| {
            let d = pb - pa;
            let l = d.length();
            let u = if l > 0.0 { d / l } else { vec2(1.0, 0.0) };
            for (q, s) in [(pa, 1.0), (pb, -1.0)] {
                let tip = q + u * s * 7.0;
                let n = vec2(-u.y, u.x) * 3.0;
                p.add(egui::Shape::convex_polygon(vec![q, tip + n, tip - n], col, Stroke::NONE));
            }
        };
        let dim_lines = |xa: Pos2, pa: Pos2, xb: Pos2, pb: Pos2, col: Color32| {
            let st = Stroke::new(1.0, col);
            p.extend(egui::Shape::dashed_line(&[xa, pa], st, 3.0, 3.0));
            p.extend(egui::Shape::dashed_line(&[xb, pb], st, 3.0, 3.0));
            p.line_segment([pa, pb], st);
            arrows(pa, pb, col);
        };
        for s in crate::facts::of(&self.project).measured.iter().map(|&i| &list[i]).filter(|s| !crate::drawlayers::hidden(s) && !crate::laserview::hidden(s)) {
            let sid = s_str(s, "id").to_string();
            for (i, d) in arr(s, "lineDims").iter().enumerate() {
                if !points_ok(s, d) {
                    continue;
                }
                let pts = arr(s, "points");
                let (a, b) = (&pts[num(d, "i") as usize], &pts[num(d, "j") as usize]);
                let (axx, ayy, bx, by) = (num(a, "x"), num(a, "y"), num(b, "x"), num(b, "y"));
                let l = hypot2(bx - axx, by - ayy);
                if l < 1e-9 {
                    continue;
                }
                let off = num(d, "off");
                let (nx, ny) = (-(by - ayy) / l, (bx - axx) / l);
                let rf = DimRef { kind: "line", shape_id: sid.clone(), idx: i };
                let col = if sel == Some(&rf) { GREEN } else { BLUE };
                let (pa, pb) = (scr(axx + nx * off, ayy + ny * off), scr(bx + nx * off, by + ny * off));
                dim_lines(scr(axx, ayy), pa, scr(bx, by), pb, col);
                label(&mark(fmt(l), d), pa + (pb - pa) / 2.0, rf);
            }
            if arr(s, "cons").is_empty() && arr(s, "dims").is_empty() {
                continue;
            }
            let Some(ob) = shapes::shape_bounds(s) else { continue };
            for (i, cn) in arr(s, "cons").iter().enumerate() {
                let Some(rb) = by_id(list, s_str(cn, "ref")).and_then(|k| shapes::shape_bounds(&list[k])) else { continue };
                let rf = DimRef { kind: "cons", shape_id: sid.clone(), idx: i };
                let axis = s_str(cn, "axis");
                if shapes::truthy(cn.get("center")) {
                    // mittig: kleines Zeichen in der Mitte der Form (nur einmal je Form, bei der x-Bedingung)
                    if axis != "x" {
                        continue;
                    }
                    let c = scr((ob.min_x + ob.max_x) / 2.0, (ob.min_y + ob.max_y) / 2.0);
                    let st = Stroke::new(1.2, BLUE);
                    p.circle_stroke(c, 6.0, st);
                    p.line_segment([c - vec2(9.0, 0.0), c + vec2(9.0, 0.0)], st);
                    p.line_segment([c - vec2(0.0, 9.0), c + vec2(0.0, 9.0)], st);
                    label("⊕", c + vec2(16.0, -12.0), rf);
                    continue;
                }
                let x = axis == "x";
                let a = anchor(&rb, axis, s_str(cn, "rk"));
                let b = anchor(&ob, axis, s_str(cn, "ok"));
                let ea = if x { ay(&rb, "c") } else { ax(&rb, "c") };
                let eb = if x { ay(&ob, "c") } else { ax(&ob, "c") };
                let pos = num(cn, "pos");
                let pt = |u: f64, w: f64| if x { scr(u, w) } else { scr(w, u) };
                let col = if sel == Some(&rf) { GREEN } else { BLUE };
                let (pa, pb) = (pt(a, pos), pt(b, pos));
                dim_lines(pt(a, ea), pa, pt(b, eb), pb, col);
                label(&mark(fmt(num(cn, "value").abs()), cn), pa + (pb - pa) / 2.0, rf);
            }
            for (i, d) in arr(s, "dims").iter().enumerate() {
                let x = s_str(d, "axis") == "x";
                let pos = num(d, "pos");
                let (a, b) = if x { (ob.min_x, ob.max_x) } else { (ob.min_y, ob.max_y) };
                let e = if x {
                    if pos > ob.max_y { ob.max_y } else { ob.min_y }
                } else if pos > ob.max_x {
                    ob.max_x
                } else {
                    ob.min_x
                };
                let pt = |u: f64, w: f64| if x { scr(u, w) } else { scr(w, u) };
                let rf = DimRef { kind: "size", shape_id: sid.clone(), idx: i };
                let col = if sel == Some(&rf) { GREEN } else { BLUE };
                let (pa, pb) = (pt(a, pos), pt(b, pos));
                dim_lines(pt(a, e), pa, pt(b, e), pb, col);
                label(&if livevars::of_dim(list, &rf).is_some() { format!("= {}", fmt(b - a)) } else { fmt(b - a) }, pa + (pb - pa) / 2.0, rf);
            }
        }
        drop(labels);
        // Vorschau beim Anlegen
        if self.ed.tool == Tool::Dim {
            if let Some(a) = &self.ms.a {
                for q in [Some(a), self.ms.b.as_ref()].into_iter().flatten() {
                    p.circle_filled(scr(q.pt[0], q.pt[1]), 4.0, BLUE);
                }
                if let Some(b) = &self.ms.b {
                    let (x, pos) = placement(a.pt, b.pt, self.ms.mouse);
                    let pt = |u: f64, w: f64| if x { scr(u, w) } else { scr(w, u) };
                    let k = if x { 0 } else { 1 };
                    let (pa, pb) = (pt(a.pt[k], pos), pt(b.pt[k], pos));
                    p.extend(egui::Shape::dashed_line(&[pa, pb], Stroke::new(1.0, BLUE), 4.0, 3.0));
                    let text = format!("{} {}", fmt((b.pt[k] - a.pt[k]).abs()), crate::unitfld::unit());
                    p.text(pa + (pb - pa) / 2.0 - vec2(0.0, 8.0), egui::Align2::CENTER_BOTTOM, text, FontId::proportional(11.0), BLUE);
                }
            }
        }
        if self.ed.tool == Tool::LineDim {
            if let Some((a, b)) = self.ms.hover {
                p.line_segment([scr(a[0], a[1]), scr(b[0], b[1])], Stroke::new(3.0, GREEN));
            }
        }
    }

    /// Taste (Entf, Enter): true = verbraucht
    pub fn ms_key(&mut self, key: &str) -> bool {
        if key == "delete" {
            if let Some(rf) = self.ms.sel.take() {
                self.ms_change(|list| {
                    delete_dim(list, &rf);
                });
                return true;
            }
        }
        false
    }
    pub fn ms_cancel(&mut self) {
        self.ms.a = None;
        self.ms.b = None;
        self.ms.hover = None;
    }
    pub fn ms_escape(&mut self) -> bool {
        let busy = self.ms.a.is_some() || self.ms.edit.is_some();
        self.ms.a = None;
        self.ms.b = None;
        self.ms.edit = None;
        busy
    }
    /// andere Art der Bedingung gewählt (Leiste)
    pub fn ms_kind_changed(&mut self) {
        self.ms_cancel();
        self.con_reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(id: &str, x: f64, y: f64, w: f64, h: f64) -> Value {
        let mut seed = 1;
        let mut s = edit::polyline(&mut seed, &shapes::make_rect_points(x, y, x + w, y + h, 0.0), true, "outside");
        s["id"] = json!(id);
        s
    }

    #[test]
    fn distances_are_solved_after_a_change_and_only_then() {
        let mut t = crate::slots::tests::app();
        t.app.project = crate::project::Project::empty();
        *t.app.project.shapes_mut() = vec![rect("a", 0.0, 0.0, 20.0, 20.0), rect("b", 50.0, 0.0, 10.0, 10.0)];
        // ohne Maße: kein Schreiben, die Kennung der Formen bleibt
        let rev = t.app.project.beds.rev();
        t.app.ms_solve();
        t.app.ms_solve();
        assert_eq!(t.app.project.beds.rev(), rev);
        let l = t.app.project.shapes_mut();
        let (a, b) = (nearest_anchor(&l[0], [19.0, 1.0]).unwrap(), nearest_anchor(&l[1], [51.0, 1.0]).unwrap());
        add_distance(l, &a, &b, "x", -20.0);
        t.app.ms_solve();
        let rev = t.app.project.beds.rev();
        for _ in 0..3 {
            t.app.ms_solve();
        }
        assert_eq!(t.app.project.beds.rev(), rev);
        // die Bezugsform wandert: die andere folgt, danach ist wieder Ruhe
        shapes::translate_shape(&mut t.app.project.shapes_mut()[0], 10.0, 0.0);
        t.app.ms_solve();
        t.app.ms_solve();
        assert_eq!(shapes::shape_bounds(&t.app.project.shapes()[1]).unwrap().min_x, 60.0);
        let rev = t.app.project.beds.rev();
        t.app.ms_solve();
        assert_eq!(t.app.project.beds.rev(), rev);
    }

    #[test]
    fn distance_follows_the_reference() {
        let mut list = vec![rect("a", 0.0, 0.0, 20.0, 20.0), rect("b", 50.0, 0.0, 10.0, 10.0)];
        let a = nearest_anchor(&list[0], [19.0, 1.0]).unwrap();
        let b = nearest_anchor(&list[1], [51.0, 1.0]).unwrap();
        assert_eq!((a.kx, a.ky, b.kx, b.ky), ("r", "b", "l", "b"));
        add_distance(&mut list, &a, &b, "x", -20.0);
        assert_eq!(list[1]["cons"][0], json!({ "axis": "x", "ref": "a", "rk": "r", "ok": "l", "value": 30.0, "pos": -20.0 }));
        solve(&mut list);
        assert_eq!(list[1]["cons"][0]["lastRef"], json!(20.0));
        // Bezugsform 10 nach rechts → die abhängige wandert mit
        shapes::translate_shape(&mut list[0], 10.0, 0.0);
        assert!(solve(&mut list));
        assert_eq!(shapes::shape_bounds(&list[1]).unwrap().min_x, 60.0);
        // abhängige selbst verschieben → nur das Maß ändert sich
        shapes::translate_shape(&mut list[1], 4.0, 0.0);
        assert!(!solve(&mut list));
        assert_eq!(list[1]["cons"][0]["value"], json!(34.0));
        // Wert eingeben: 25 mm = 50 Welt-Pixel
        let rf = DimRef { kind: "cons", shape_id: "b".into(), idx: 0 };
        assert_eq!(dim_value(&list, &rf), Some(17.0));
        assert!(set_dim_value(&mut list, &rf, 25.0).0);
        assert_eq!(shapes::shape_bounds(&list[1]).unwrap().min_x, 80.0);
        assert!(delete_dim(&mut list, &rf));
        assert!(arr(&list[1], "cons").is_empty());
        assert_eq!(fmt(34.5), "17,25");
        // Zoll: Anzeige und Eingabe, unverändert bleibt der mm-Wert genau
        crate::unitfld::set(true);
        assert_eq!(fmt(25.4), "0,5");
        assert!((typed_mm("1/2", Some(30.0)) - 12.7).abs() < 1e-9);
        assert_eq!(typed_mm(&crate::unitfld::to_field("17.25"), Some(17.25)), 17.25);
        crate::unitfld::set(false);
        assert_eq!(typed_mm("5+1", Some(3.0)), 6.0);
    }

    #[test]
    fn size_and_line_dims() {
        let mut s = rect("r", 0.0, 0.0, 40.0, 20.0);
        add_size(&mut s, "x", -10.0);
        add_size(&mut s, "x", -12.0);
        assert_eq!(s["dims"], json!([{ "axis": "x", "pos": -12.0 }]));
        let mut list = vec![s];
        let rf = DimRef { kind: "size", shape_id: "r".into(), idx: 0 };
        assert_eq!(dim_value(&list, &rf), Some(20.0));
        set_dim_value(&mut list, &rf, 30.0);
        let b = shapes::shape_bounds(&list[0]).unwrap();
        assert_eq!((b.min_x, b.max_x, b.max_y), (0.0, 60.0, 20.0));
        // Linie bemaßen: Unterkante
        assert_eq!(line_dim_pick(&list[0], [10.0, 1.0]), Ok(Some(([0.0, 0.0], [60.0, 0.0]))));
        let rf = add_line_dim(&mut list[0], [10.0, 1.0], 13.0).unwrap();
        assert_eq!(rf, DimRef { kind: "line", shape_id: "r".into(), idx: 0 });
        assert_eq!(list[0]["lineDims"][0]["n"], json!(4));
        assert_eq!(dim_value(&list, &rf), Some(30.0));
        assert!(set_dim_value(&mut list, &rf, 35.0).0);
        assert_eq!(dim_value(&list, &rf), Some(35.0));
        // Kurven, Bögen: Grund statt Stück
        let arc = json!({ "type": "arc", "x": 0, "y": 0, "w": 10, "h": 0, "midX": 5, "midY": 5 });
        assert_eq!(line_dim_pick(&arc, [5.0, 5.0]), Err("curve"));
        assert_eq!(placement([0.0, 0.0], [10.0, 0.0], [5.0, -8.0]), (true, -8.0));
        assert_eq!(placement([0.0, 0.0], [10.0, 0.0], [14.0, 0.0]), (false, 14.0));
    }
}
