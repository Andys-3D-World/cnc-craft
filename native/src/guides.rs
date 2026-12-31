//! LINEAL UND HILFSLINIEN: am oberen und linken Rand der Zeichenfläche steht ein Lineal. Aus ihm zieht man Hilfslinien
//! heraus, an denen Formen, Griffe und Zeichenpunkte einrasten.
//!
//! - Hilfslinien gehören zum Projekt (`guides`: [{axis: "x"|"y", pos: mm, bed?: Nummer ab 1 weggelassen, fx?: Formel}]) und
//!   zu einem Bett. "x" = senkrechte Linie bei X = pos, "y" = waagerechte bei Y = pos.
//! - `fx` ist eine Formel mit den Variablen des Projekts (livevars.rs): ändert sich die Variable, wandert die Linie mit.
//!   Von Hand verschoben fällt die Formel weg.
//! - Sie sind nur Zeichenhilfe: kein G-Code, kein Export. Projekte ohne Hilfslinien bleiben Zeichen für Zeichen gleich.
use crate::edit::{self, Tool};
use crate::livevars::{self, Vars};
use crate::project::{Project, MM_TO_PX};
use crate::shapes::{self, Bounds};
use crate::theme::{self, ACCENT, BG_INPUT, BG_PANEL, BORDER, DANGER, LABEL, MUTED, TEXT};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Response, Stroke, StrokeKind};
use serde_json::{json, Value};

/// Schlüssel in der Projektdatei
pub const KEY: &str = "guides";
pub const MAX: usize = 200;
const POS_MAX: f64 = 100_000.0;
/// Breite des Lineals links und Höhe oben (Bildschirm-Punkte)
pub const LEFT: f32 = 28.0;
pub const TOP: f32 = 17.0;
/// Abstand der Zahlen vom rechten Rand des linken Lineals
const LABEL_GAP: f32 = 4.0;
/// Umkreis zum Anfassen und zum Einrasten
const GRAB: f32 = 4.0;
const SNAP_PX: f64 = 8.0;
/// ab diesem Weg ist es Ziehen und kein Klick
const MOVED: f32 = 3.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub bed: usize,
    /// true = senkrecht (fester X-Wert)
    pub vert: bool,
    /// Lage in mm
    pub pos: f64,
    pub fx: Option<String>,
}

// ------------------------------------------------------------------ Rechnung (ohne Fenster)

/// aus der Datei, geprüft (fremde Dateien: nur endliche Zahlen, höchstens MAX)
pub fn parse(v: Option<&Value>) -> Vec<Guide> {
    let one = |o: &Value| -> Option<Guide> {
        let vert = match o.get("axis")?.as_str()? {
            "x" => true,
            "y" => false,
            _ => return None,
        };
        let pos = o.get("pos")?.as_f64().filter(|p| p.is_finite() && p.abs() <= POS_MAX)?;
        let bed = o.get("bed").and_then(Value::as_u64).unwrap_or(0) as usize;
        let fx = o.get(livevars::FX).and_then(Value::as_str).filter(|t| t.len() <= livevars::MAX_TEXT).map(str::to_string);
        Some(Guide { bed, vert, pos, fx })
    };
    v.and_then(Value::as_array).into_iter().flatten().filter_map(one).take(MAX).collect()
}

pub fn of(p: &Project) -> Vec<Guide> {
    parse(p.data.get(KEY))
}

/// None = keine Hilfslinien (kein Feld in der Datei)
pub fn to_value(list: &[Guide]) -> Option<Value> {
    let one = |g: &Guide| {
        let mut o = json!({ "axis": if g.vert { "x" } else { "y" }, "pos": g.pos });
        if g.bed > 0 {
            o["bed"] = g.bed.into();
        }
        if let Some(f) = &g.fx {
            o[livevars::FX] = f.as_str().into();
        }
        o
    };
    (!list.is_empty()).then(|| Value::Array(list.iter().map(one).collect()))
}

/// Formeln neu rechnen; was sich nicht ausrechnen lässt, bleibt stehen. `gone` = gelöschte Variable: Formel fällt weg
pub fn enforce(list: &mut [Guide], vars: &Vars, gone: Option<&str>) {
    for g in list {
        if g.fx.as_deref().is_some_and(|f| gone.is_some_and(|n| livevars::names_in(f).contains(n))) {
            g.fx = None;
        }
        if let Some(v) = g.fx.as_deref().and_then(|f| vars.field("x", f).ok()) {
            g.pos = v;
        }
    }
}

/// so viele Hilfslinien benutzen diese Variable
pub fn uses(p: &Project, name: &str) -> usize {
    of(p).iter().filter(|g| g.fx.as_deref().is_some_and(|f| livevars::names_in(f).contains(name))).count()
}

/// Bett i gelöscht: seine Linien fallen weg, die der Betten dahinter rücken nach vorn
pub fn bed_gone(v: &mut Option<Value>, i: usize) {
    let mut l = parse(v.as_ref());
    if l.is_empty() {
        return;
    }
    l.retain(|g| g.bed != i);
    l.iter_mut().for_each(|g| g.bed -= usize::from(g.bed > i));
    *v = to_value(&l);
}

/// Bett i kam zurück an seine Stelle: die Linien der Betten ab dort rücken nach hinten, seine eigenen kommen wieder
pub fn bed_back(p: &mut Project, i: usize, own: &[Guide]) {
    let mut l = of(p);
    if l.is_empty() && own.is_empty() {
        return;
    }
    l.iter_mut().for_each(|g| g.bed += usize::from(g.bed >= i));
    // vor die Linien der Betten dahinter, dann steht die Liste wieder wie vorher
    let at = l.iter().position(|g| g.bed > i).unwrap_or(l.len());
    l.splice(at..at, own.iter().cloned());
    match to_value(&l) {
        Some(v) => p.data.insert(KEY.into(), v),
        None => p.data.shift_remove(KEY),
    };
}

/// Linien eines Betts in Welt-Pixeln, zum Einrasten
#[derive(Clone, Debug, Default)]
pub struct Lines {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// nächste Linie zu einem von mehreren Werten: (Verschiebung, Linie)
fn near(lines: &[f64], at: &[f64], radius: f64) -> Option<(f64, f64)> {
    let all = lines.iter().flat_map(|l| at.iter().map(move |a| (l - a, *l)));
    all.filter(|(d, _)| d.abs() <= radius).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}

/// Punkt an die Hilfslinien; die andere Richtung bleibt, wie `base` sie vorgibt (Raster oder frei)
pub fn snap_to(l: &Lines, raw: [f64; 2], base: [f64; 2], radius: f64) -> Option<[f64; 2]> {
    let (x, y) = (near(&l.x, &[raw[0]], radius), near(&l.y, &[raw[1]], radius));
    (x.is_some() || y.is_some()).then(|| [x.map_or(base[0], |v| v.1), y.map_or(base[1], |v| v.1)])
}

/// Verschieben: Kanten oder Mitte der Auswahl (`b` = Rahmen vor dem Ziehen) an die Hilfslinien. `raw` = Weg der Maus,
/// `base` = Weg nach dem Raster. Eine gesperrte Achse (Weg 0 bei Ortho) bleibt. Antwort: Weg und Fangpunkt
pub fn snap_move(l: &Lines, b: &Bounds, raw: [f64; 2], base: [f64; 2], free: [bool; 2], radius: f64) -> Option<([f64; 2], [f64; 2])> {
    let at = |lo: f64, hi: f64, d: f64| [lo + d, (lo + hi) / 2.0 + d, hi + d];
    let x = near(&l.x, &at(b.min_x, b.max_x, raw[0]), radius).filter(|_| free[0]);
    let y = near(&l.y, &at(b.min_y, b.max_y, raw[1]), radius).filter(|_| free[1]);
    if x.is_none() && y.is_none() {
        return None;
    }
    let d = [x.map_or(base[0], |v| raw[0] + v.0), y.map_or(base[1], |v| raw[1] + v.0)];
    let mark = [x.map_or((b.min_x + b.max_x) / 2.0 + d[0], |v| v.1), y.map_or((b.min_y + b.max_y) / 2.0 + d[1], |v| v.1)];
    Some((d, mark))
}

/// auf welchen Achsen `snap_move` etwas findet
pub fn hits(l: &Lines, b: &Bounds, raw: [f64; 2], radius: f64) -> [bool; 2] {
    let one = |lines: &[f64], lo: f64, hi: f64, d: f64| near(lines, &[lo + d, (lo + hi) / 2.0 + d, hi + d], radius).is_some();
    [one(&l.x, b.min_x, b.max_x, raw[0]), one(&l.y, b.min_y, b.max_y, raw[1])]
}

/// Größe am Griff ziehen: die gezogene Kante an die Hilfslinien. `a` = Festpunkt, `h` = Weg vom Festpunkt zum Griff vor dem
/// Ziehen, `same` = Seitenverhältnis bleibt. Antwort: neue Faktoren und Fangpunkt
pub fn snap_scale(l: &Lines, a: [f64; 2], h: [f64; 2], s: [f64; 2], same: bool, radius: f64) -> Option<([f64; 2], [f64; 2])> {
    let edge = |i: usize| a[i] + h[i] * s[i];
    let hit = |i: usize, lines: &[f64]| if h[i] == 0.0 { None } else { near(lines, &[edge(i)], radius).map(|v| (v.0.abs(), (v.1 - a[i]) / h[i])) };
    // der Griff darf nicht über den Festpunkt hinaus
    let (x, y) = (hit(0, &l.x).filter(|v| v.1 > 1e-3), hit(1, &l.y).filter(|v| v.1 > 1e-3));
    let n = if same {
        let f = [x, y].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0))?.1;
        [f, f]
    } else if x.is_none() && y.is_none() {
        return None;
    } else {
        [x.map_or(s[0], |v| v.1), y.map_or(s[1], |v| v.1)]
    };
    Some((n, [a[0] + h[0] * n[0], a[1] + h[1] * n[1]]))
}

/// Schritt, auf den eine gezogene Linie rundet: der feinste, der am Bildschirm mindestens 2 Punkte groß ist
fn round_step(px_per_unit: f64) -> f64 {
    [0.1, 0.5, 1.0, 5.0, 10.0].into_iter().find(|s| s * px_per_unit >= 2.0).unwrap_or(10.0)
}

/// Wo eine gezogene Linie landet (mm): an Kanten und Mitten der Formen und des Betts, sonst auf Raster bzw. runde Werte
pub fn place(raw: f64, targets: &[f64], px_per_mm: f64, grid: Option<f64>, inch: bool) -> f64 {
    if let Some((_, t)) = near(targets, &[raw], SNAP_PX / px_per_mm.max(1e-9)) {
        return t;
    }
    let step = match grid {
        Some(g) => g.max(0.01),
        None if inch => round_step(px_per_mm * 25.4 * 0.1) * 2.54,
        None => round_step(px_per_mm),
    };
    let v = (raw / step).round() * step;
    (v * 1e6).round() / 1e6
}

/// Kanten und Mitten, an denen eine gezogene Linie einrastet (mm)
fn targets(p: &Project, vert: bool) -> Vec<f64> {
    let bed = if vert { p.bed[0] } else { p.bed[1] };
    let mut out = vec![0.0, bed / 2.0, bed];
    for b in p.shapes().iter().filter(|s| !crate::laserview::unseen(s)).filter_map(shapes::shape_bounds) {
        let (lo, hi) = if vert { (b.min_x, b.max_x) } else { (b.min_y, b.max_y) };
        out.extend([lo, (lo + hi) / 2.0, hi].map(|v| v / MM_TO_PX));
    }
    out.retain(|v| v.is_finite());
    out
}

// ------------------------------------------------------------------ Bedienung

pub struct Drag {
    /// Nummer in der Liste; None = neue Linie aus dem Lineal
    idx: Option<usize>,
    vert: bool,
    pos: f64,
    from: Pos2,
    moved: bool,
    /// Maus liegt auf dem Lineal oder außerhalb: loslassen löscht bzw. legt nichts an
    away: bool,
    targets: Vec<f64>,
}

pub struct EditBox {
    idx: usize,
    text: String,
    err: String,
    at: Pos2,
    focused: bool,
}

#[derive(Default)]
pub struct State {
    pub drag: Option<Drag>,
    pub edit: Option<EditBox>,
    hover: Option<usize>,
    on_ruler: Option<bool>,
}

fn len(mm: f64) -> String {
    crate::unitfld::fmt_len(mm, 2.0)
}

fn zone(vr: Rect, p: Pos2) -> Option<Option<bool>> {
    if !vr.contains(p) {
        return None;
    }
    // unten steht die Statuszeile
    let (top, left) = (p.y < vr.min.y + TOP, p.x < vr.min.x + LEFT && p.y < vr.max.y - crate::chrome::STATUS_H);
    match (top, left) {
        (true, true) => Some(None),
        // aus dem oberen Lineal kommt eine waagerechte Linie, aus dem linken eine senkrechte
        (true, false) => Some(Some(false)),
        (false, true) => Some(Some(true)),
        _ => None,
    }
}

/// Zahl im linken Lineal: ist sie zu lang für den Streifen (−1000 und mehr), kleiner – sonst fehlte vorn das Minus
fn left_label(p: &egui::Painter, v: f64) -> std::sync::Arc<egui::Galley> {
    let mut font = theme::mono(8.0);
    loop {
        let g = p.layout_no_wrap(crate::view2d::fix(v, 2), font.clone(), LABEL);
        if g.size().x <= LEFT - LABEL_GAP - 1.0 || font.size <= 4.0 {
            return g;
        }
        font.size -= 0.25;
    }
}

impl App {
    /// Lineal und Hilfslinien sichtbar? (nicht im schrägen 3D-Entwurf)
    pub(crate) fn rulers_on(&self) -> bool {
        self.dt.opts.rulers && !self.d3_on()
    }

    pub(crate) fn toggle_rulers(&mut self) {
        self.dt.opts.rulers = !self.dt.opts.rulers;
        self.gd = State::default();
        self.dt_save();
    }

    /// Hilfslinien des aktiven Betts zum Einrasten (leer, wenn ausgeblendet oder der Objektfang aus ist)
    pub(crate) fn guide_lines(&self) -> Lines {
        let mut l = Lines::default();
        if self.rulers_on() && self.dt.opts.snap_objects && self.project.data.contains_key(KEY) {
            for g in of(&self.project).into_iter().filter(|g| g.bed == self.project.active) {
                if g.vert { &mut l.x } else { &mut l.y }.push(g.pos * MM_TO_PX);
            }
        }
        l
    }

    fn guide_at(&self, vr: Rect, p: Pos2) -> Option<usize> {
        let d = |g: &Guide| {
            let s = self.view.to_screen(vr, (g.pos * MM_TO_PX) as f32, (g.pos * MM_TO_PX) as f32);
            if g.vert { (s.x - p.x).abs() } else { (s.y - p.y).abs() }
        };
        of(&self.project).iter().enumerate().filter(|(_, g)| g.bed == self.project.active).map(|(i, g)| (i, d(g))).filter(|v| v.1 <= GRAB).min_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0)
    }

    /// jedes Bild: was unter der Maus war, gilt nicht mehr
    pub(crate) fn guide_idle(&mut self) {
        self.gd.hover = None;
        self.gd.on_ruler = None;
    }

    /// Maus am Lineal und an den Hilfslinien. true = die Werkzeuge bekommen die Maus in diesem Bild nicht
    pub(crate) fn guide_input(&mut self, ui: &egui::Ui, resp: &Response, vr: Rect, tol: f64) -> bool {
        if !self.rulers_on() {
            self.gd.drag = None;
            self.gd.edit = None;
            return false;
        }
        if self.gd.edit.is_some() {
            self.guide_edit(ui.ctx());
            return true;
        }
        let (pressed, down, now, alt) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.latest_pos(), i.modifiers.alt));
        if let Some(mut d) = self.gd.drag.take() {
            if let Some(p) = now {
                d.moved |= p.distance(d.from) > MOVED;
                let w = self.view.to_world(vr, p);
                let raw = if d.vert { w[0] } else { w[1] } / MM_TO_PX;
                d.away = !vr.contains(p) || zone(vr, p) == Some(Some(d.vert)) || zone(vr, p) == Some(None);
                if d.moved {
                    d.pos = if alt {
                        (raw * 100.0).round() / 100.0
                    } else {
                        let t: &[f64] = if self.dt.opts.snap_objects { &d.targets } else { &[] };
                        place(raw, t, self.view.scale as f64 * MM_TO_PX, self.st.snap_grid.then_some(self.st.grid_step), crate::unitfld::inch())
                    };
                }
            }
            if down {
                self.gd.drag = Some(d);
                return true;
            }
            return self.guide_drop(d, resp, vr);
        }
        let Some(p) = resp.hover_pos() else { return false };
        let z = zone(vr, p);
        let mut idx = None;
        if z.is_none() {
            if self.ed.tool != Tool::Select || down && !pressed {
                return false;
            }
            idx = self.guide_at(vr, p).filter(|_| {
                let w = self.view.to_world(vr, p);
                !self.grip_hit(vr, p) && edit::hit(&self.project, w[0], w[1], tol).is_none()
            });
            self.gd.hover = idx;
            if idx.is_none() {
                return false;
            }
        }
        self.gd.on_ruler = z.flatten();
        if pressed {
            let g = idx.and_then(|i| of(&self.project).get(i).cloned());
            let vert = g.as_ref().map(|g| g.vert).or(z.flatten());
            if let Some(vert) = vert {
                let pos = g.map_or(0.0, |g| g.pos);
                self.gd.drag = Some(Drag { idx, vert, pos, from: p, moved: false, away: idx.is_none(), targets: targets(&self.project, vert) });
            }
            // schneller Klick: im selben Bild schon wieder losgelassen
            if !down {
                return self.gd.drag.take().is_none_or(|d| self.guide_drop(d, resp, vr));
            }
            return true;
        }
        // auf dem Lineal bekommt kein Werkzeug die Maus
        z.is_some()
    }

    fn guide_drop(&mut self, d: Drag, resp: &Response, vr: Rect) -> bool {
        let mut list = of(&self.project);
        if !d.moved {
            if !resp.double_clicked() {
                // einfacher Klick auf eine Linie: wie ein Klick ins Leere; auf dem Lineal: nichts
                return d.idx.is_none();
            }
            // Doppelklick: genaue Lage tippen; auf dem Lineal erst eine Linie an dieser Zahl anlegen
            let i = match d.idx {
                Some(i) => i,
                None => {
                    let w = self.view.to_world(vr, d.from);
                    let vert = !d.vert;
                    let raw = if vert { w[0] } else { w[1] } / MM_TO_PX;
                    let pos = place(raw, &[], self.view.scale as f64 * MM_TO_PX, None, crate::unitfld::inch());
                    if !self.guide_add(&mut list, vert, pos) {
                        return true;
                    }
                    list.len() - 1
                }
            };
            if let Some(g) = list.get(i) {
                let text = g.fx.clone().unwrap_or_else(|| len(g.pos));
                let at = d.from + if d.idx.is_none() { vec2(10.0, 14.0) } else { vec2(10.0, 10.0) };
                self.gd.edit = Some(EditBox { idx: i, text, err: String::new(), at, focused: false });
            }
            return true;
        }
        match d.idx {
            None if d.away => {}
            None => {
                self.guide_add(&mut list, d.vert, d.pos);
            }
            Some(i) if i >= list.len() => {}
            Some(i) if d.away => {
                list.remove(i);
                self.ed.set_guides(&mut self.project, &list);
            }
            Some(i) => {
                if (list[i].pos - d.pos).abs() > 1e-9 {
                    list[i].pos = d.pos;
                    if list[i].fx.take().is_some() {
                        self.log(self.tx.tv("nat.var.released", &[("n", "1".into())]));
                    }
                    self.ed.set_guides(&mut self.project, &list);
                }
            }
        }
        true
    }

    fn guide_add(&mut self, list: &mut Vec<Guide>, vert: bool, pos: f64) -> bool {
        if list.len() >= MAX {
            self.log(self.tx.tv("nat.gd.full", &[("n", MAX.to_string())]));
            return false;
        }
        list.push(Guide { bed: self.project.active, vert, pos, fx: None });
        self.ed.set_guides(&mut self.project, list);
        true
    }

    /// Escape: Ziehen abbrechen bzw. Feld zu
    pub(crate) fn guide_escape(&mut self) -> bool {
        self.gd.drag.take().is_some() | self.gd.edit.take().is_some()
    }

    /// kleines Feld an der Linie: Zahl, Rechnung oder Formel, Löschen
    fn guide_edit(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.gd.edit.take() else { return };
        let mut list = of(&self.project);
        let Some(g) = list.get(e.idx).cloned() else { return };
        let vars = Vars::of(&self.project);
        #[derive(PartialEq)]
        enum Do {
            Stay,
            Take,
            Delete,
            All,
        }
        let mut act = Do::Stay;
        let r = egui::Area::new(egui::Id::unique("guide-edit")).order(egui::Order::Foreground).constrain_to(self.view.rect).fixed_pos(e.at).show(ctx, |ui| {
            egui::Frame::new().fill(BG_PANEL).stroke(Stroke::new(1.0, BORDER)).corner_radius(8).inner_margin(8).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(if g.vert { "X" } else { "Y" });
                    let fx = vars.is_formula(&e.text);
                    let te = crate::theme::line(&mut e.text).id(egui::Id::unique("guide-edit-text")).char_limit(200).desired_width(130.0);
                    let r = ui.add(te);
                    if !e.focused {
                        r.request_focus();
                        e.focused = true;
                    }
                    if r.changed() {
                        e.err.clear();
                    }
                    // Formeln rechnen immer in mm
                    ui.label(egui::RichText::new(if fx { "mm" } else { crate::unitfld::unit() }).color(MUTED));
                    if ui.button(self.tx.t("nat.gd.delete")).clicked() {
                        act = Do::Delete;
                    }
                });
                if !e.err.is_empty() {
                    ui.set_max_width(240.0);
                    ui.add(egui::Label::new(egui::RichText::new(&e.err).color(theme::WARNING)).wrap());
                }
                if list.iter().filter(|q| q.bed == g.bed).count() > 1 && ui.button(self.tx.t("nat.gd.deleteAll")).clicked() {
                    act = Do::All;
                }
            });
        });
        let (enter, esc, out) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape), i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.response.rect.contains(p))));
        if esc {
            return;
        }
        if act == Do::Stay && (enter || out) {
            act = Do::Take;
        }
        match act {
            Do::Stay => self.gd.edit = Some(e),
            Do::Delete => {
                list.remove(e.idx);
                self.ed.set_guides(&mut self.project, &list);
            }
            Do::All => {
                list.retain(|q| q.bed != g.bed);
                self.ed.set_guides(&mut self.project, &list);
            }
            Do::Take => {
                if e.text.trim() == g.fx.clone().unwrap_or_else(|| len(g.pos)) {
                    return;
                }
                let formula = vars.is_formula(&e.text);
                let v = if formula { vars.field("x", &e.text).map_err(|x| x.text(&self.tx)) } else { Ok(crate::measure::typed_mm(&e.text, Some(g.pos))).and_then(|v| if v.is_finite() && v.abs() <= POS_MAX { Ok(v) } else { Err(self.tx.t("calc.syntax")) }) };
                match v {
                    Ok(pos) => {
                        list[e.idx].pos = pos;
                        list[e.idx].fx = formula.then(|| livevars::clean(&e.text).to_string());
                        self.ed.set_guides(&mut self.project, &list);
                    }
                    Err(m) if enter => {
                        e.err = m;
                        e.focused = false;
                        self.gd.edit = Some(e);
                    }
                    // daneben geklickt: die Linie bleibt, wo sie ist
                    Err(m) => self.log(m),
                }
            }
        }
    }

    /// Mauszeiger über Lineal und Hilfslinien
    pub(crate) fn guide_cursor(&self) -> Option<egui::CursorIcon> {
        let list;
        let vert = if let Some(d) = &self.gd.drag {
            d.vert
        } else if let Some(v) = self.gd.on_ruler {
            v
        } else {
            list = of(&self.project);
            list.get(self.gd.hover?)?.vert
        };
        Some(if vert { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical })
    }

    /// Text der Statuszeile über Lineal und Hilfslinien
    pub(crate) fn guide_hint(&self) -> Option<String> {
        if self.gd.drag.as_ref().is_some_and(|d| d.moved) {
            return Some(self.tx.t("nat.gd.hintDrag"));
        }
        if self.gd.hover.is_some() {
            return Some(self.tx.t("nat.gd.hintLine"));
        }
        self.gd.on_ruler.map(|_| self.tx.t("nat.gd.hintRuler"))
    }

    /// die Linien selbst, unter der Auswahl
    pub(crate) fn guide_overlay(&self, ctx: &egui::Context, p: &egui::Painter, vr: Rect) {
        if !self.rulers_on() {
            return;
        }
        // auf heller Fläche (helles Thema, Materialansicht) dunkler
        let pale = self.light() || self.a2.mat_view.is_some();
        let col = if pale { Color32::from_rgb(0x00, 0x7c, 0x9e) } else { Color32::from_rgb(0x22, 0xc8, 0xe6) };
        // bei mehreren Betten nur im eigenen Bett
        let b = self.project.bed;
        let bed = Rect::from_two_pos(self.view.to_screen(vr, 0.0, 0.0), self.view.to_screen(vr, (b[0] * MM_TO_PX) as f32, (b[1] * MM_TO_PX) as f32));
        let area = if self.project.beds.len() > 1 { bed.expand(6.0).intersect(vr) } else { vr };
        let line = |vert: bool, mm: f64, st: Stroke, text: Option<(String, Color32)>| {
            let s = self.view.to_screen(vr, (mm * MM_TO_PX) as f32, (mm * MM_TO_PX) as f32);
            let q = if vert { [pos2(s.x, area.min.y), pos2(s.x, area.max.y)] } else { [pos2(area.min.x, s.y), pos2(area.max.x, s.y)] };
            p.line_segment(q, st);
            if let (Some((t, c)), Some(m)) = (text, ctx.input(|i| i.pointer.latest_pos())) {
                let at = if vert { pos2(s.x + 8.0, m.y - 22.0) } else { pos2(m.x + 12.0, s.y - 22.0) };
                let g = p.layout_no_wrap(t, theme::mono(10.0), c);
                // nie unter dem Lineal oder außerhalb
                let room = Rect::from_min_max(vr.min + vec2(LEFT + 8.0, TOP + 6.0), vr.max - vec2(8.0, crate::chrome::STATUS_H + 6.0));
                let at = at.min(room.max - g.size()).max(room.min);
                let r = Rect::from_min_size(at, g.size()).expand2(vec2(5.0, 3.0));
                p.rect_filled(r, 4, BG_INPUT);
                p.rect_stroke(r, 4, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                p.galley(at, g, c);
            }
        };
        let name = |vert: bool, mm: f64| format!("{} {} {}", if vert { "X" } else { "Y" }, len(mm), crate::unitfld::unit());
        let dragged = self.gd.drag.as_ref().filter(|d| d.moved);
        for (i, g) in of(&self.project).iter().enumerate().filter(|(_, g)| g.bed == self.project.active) {
            if dragged.is_some_and(|d| d.idx == Some(i)) {
                continue;
            }
            let hot = self.gd.hover == Some(i) || self.gd.edit.as_ref().is_some_and(|e| e.idx == i);
            let text = (self.gd.hover == Some(i)).then(|| (g.fx.as_ref().map_or(name(g.vert, g.pos), |f| format!("{} = {f}", name(g.vert, g.pos))), TEXT));
            line(g.vert, g.pos, Stroke::new(if hot { 2.0 } else { 1.0 }, col.gamma_multiply(if hot { 1.0 } else { 0.8 })), text);
        }
        if let Some(d) = dragged {
            if !d.away {
                line(d.vert, d.pos, Stroke::new(1.5, col), Some((name(d.vert, d.pos), TEXT)));
            } else if d.idx.is_some() {
                line(d.vert, d.pos, Stroke::new(1.0, DANGER.gamma_multiply(0.6)), Some((self.tx.t("nat.gd.delete"), DANGER)));
            }
        }
    }

    /// Lineal oben und links, über der Zeichnung
    pub(crate) fn ruler_overlay(&self, ctx: &egui::Context, p: &egui::Painter, vr: Rect) {
        if !self.rulers_on() {
            return;
        }
        let bottom = vr.max.y - crate::chrome::STATUS_H;
        let top = Rect::from_min_max(vr.min, pos2(vr.max.x, vr.min.y + TOP));
        let left = Rect::from_min_max(vr.min, pos2(vr.min.x + LEFT, bottom));
        p.rect_filled(top, 0.0, BG_PANEL);
        p.rect_filled(left, 0.0, BG_PANEL);
        // Zahlen in der gewählten Einheit
        let unit = if crate::unitfld::inch() { 25.4 } else { 1.0 };
        let per = self.view.scale as f64 * MM_TO_PX * unit;
        let (minor, major) = crate::view2d::grid_steps(per);
        let o = self.view.to_screen(vr, 0.0, 0.0);
        let font = theme::mono(8.0);
        let each = |from: f64, to: f64, f: &mut dyn FnMut(f64, bool)| {
            let n = ((to - from) / minor).min(2000.0) as i64;
            let first = (from / minor).ceil() as i64;
            for k in first..=first + n {
                let v = k as f64 * minor;
                let r = v / major;
                f(v, (r - r.round()).abs() < 1e-6);
            }
        };
        let tick = Stroke::new(1.0, BORDER);
        let pt = p.with_clip_rect(Rect::from_min_max(pos2(left.max.x, top.min.y), top.max));
        each((left.max.x - 40.0 - o.x) as f64 / per, (vr.max.x - o.x) as f64 / per, &mut |v, big| {
            let x = o.x + (v * per) as f32;
            pt.line_segment([pos2(x, top.max.y - if big { 7.0 } else { 3.0 }), pos2(x, top.max.y)], tick);
            if big {
                pt.text(pos2(x + 2.0, top.min.y + 1.0), Align2::LEFT_TOP, crate::view2d::fix(v, 2), font.clone(), LABEL);
            }
        });
        let pl = p.with_clip_rect(Rect::from_min_max(pos2(left.min.x, top.max.y), left.max));
        each((o.y - bottom) as f64 / per, (o.y - top.max.y + 20.0) as f64 / per, &mut |v, big| {
            let y = o.y - (v * per) as f32;
            pl.line_segment([pos2(left.max.x - if big { 7.0 } else { 3.0 }, y), pos2(left.max.x, y)], tick);
            if big {
                let g = left_label(&pl, v);
                pl.galley(Align2::RIGHT_BOTTOM.anchor_size(pos2(left.max.x - LABEL_GAP, y - 1.0), g.size()).min, g, LABEL);
            }
        });
        let edge = Stroke::new(1.0, BORDER);
        p.line_segment([pos2(left.max.x, top.max.y), top.right_bottom()], edge);
        p.line_segment([pos2(left.max.x, top.max.y), left.right_bottom()], edge);
        p.text(pos2(left.center().x, top.center().y), Align2::CENTER_CENTER, crate::unitfld::unit(), font, LABEL);
        // Marke, wo die Maus ist
        if let Some(m) = ctx.input(|i| i.pointer.hover_pos()).filter(|m| vr.contains(*m) && m.y < bottom) {
            let st = Stroke::new(1.0, ACCENT);
            if m.x > left.max.x {
                p.line_segment([pos2(m.x, top.min.y), pos2(m.x, top.max.y)], st);
            }
            if m.y > top.max.y {
                p.line_segment([pos2(left.min.x, m.y), pos2(left.max.x, m.y)], st);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;
    use crate::livevars::Var;

    fn g(bed: usize, vert: bool, pos: f64, fx: Option<&str>) -> Guide {
        Guide { bed, vert, pos, fx: fx.map(str::to_string) }
    }

    #[test]
    fn file_round_trip_and_foreign_files() {
        let l = vec![g(0, true, 50.0, None), g(1, false, 12.5, Some("rand*2"))];
        let v = to_value(&l);
        assert_eq!(v, Some(json!([{ "axis": "x", "pos": 50.0 }, { "axis": "y", "pos": 12.5, "bed": 1, "fx": "rand*2" }])));
        assert_eq!(parse(v.as_ref()), l);
        assert_eq!(to_value(&[]), None);
        let bad = json!([{ "axis": "z", "pos": 1 }, { "axis": "x", "pos": "5" }, { "axis": "x", "pos": 1e9 }, 7, { "axis": "y", "pos": 3 }]);
        assert_eq!(parse(Some(&bad)), vec![g(0, false, 3.0, None)]);
        assert!(parse(Some(&json!("x"))).is_empty());
        assert_eq!(parse(Some(&Value::Array(vec![json!({ "axis": "x", "pos": 1 }); MAX + 5]))).len(), MAX);
    }

    #[test]
    fn points_and_shapes_snap() {
        let l = Lines { x: vec![100.0], y: vec![40.0] };
        assert_eq!(snap_to(&l, [103.0, 10.0], [104.0, 10.0], 5.0), Some([100.0, 10.0]));
        assert_eq!(snap_to(&l, [103.0, 38.0], [103.0, 38.0], 5.0), Some([100.0, 40.0]));
        assert_eq!(snap_to(&l, [110.0, 10.0], [110.0, 10.0], 5.0), None);
        let b = Bounds { min_x: 0.0, min_y: 0.0, max_x: 20.0, max_y: 10.0 };
        // rechte Kante an die Linie, Y bleibt frei
        assert_eq!(snap_move(&l, &b, [78.0, 3.0], [78.0, 3.0], [true, true], 5.0).unwrap().0, [80.0, 3.0]);
        // Mitte
        assert_eq!(snap_move(&l, &b, [91.0, 3.0], [91.0, 3.0], [true, true], 5.0).unwrap().0, [90.0, 3.0]);
        // gesperrte Achse bleibt
        assert_eq!(snap_move(&l, &b, [78.0, 0.0], [78.0, 0.0], [false, true], 5.0), None);
        // Griff rechts: Breite bis zur Linie; Ecke mit festem Seitenverhältnis: beide Faktoren gleich
        assert_eq!(snap_scale(&l, [0.0, 0.0], [20.0, 0.0], [4.9, 1.0], false, 5.0).unwrap().0, [5.0, 1.0]);
        assert_eq!(snap_scale(&l, [0.0, 0.0], [20.0, 10.0], [4.9, 4.9], true, 5.0).unwrap().0, [5.0, 5.0]);
        assert_eq!(snap_scale(&l, [0.0, 0.0], [20.0, 0.0], [2.0, 1.0], false, 5.0), None);
    }

    #[test]
    fn pulled_lines_land_on_round_values_and_edges() {
        // 4 Punkte je mm: 0,5-mm-Schritte, Einrasten bis 2 mm neben einer Kante
        assert_eq!(place(10.27, &[], 4.0, None, false), 10.5);
        assert_eq!(place(10.27, &[12.0], 4.0, None, false), 12.0);
        assert_eq!(place(10.27, &[12.5], 4.0, None, false), 10.5);
        assert_eq!(place(10.27, &[], 4.0, Some(2.0), false), 10.0);
        // Zoll: Zehntel bzw. Hundertstel Zoll
        let v = place(10.27, &[], 4.0, None, true) / 25.4;
        assert!(((v * 100.0).round() - v * 100.0).abs() < 1e-3, "{v}");
    }

    #[test]
    fn one_undo_step_and_variables_move_lines() {
        let mut p = Project::empty();
        let mut ed = Editor::new(1);
        let start = p.data.clone();
        ed.set_guides(&mut p, &[g(0, true, 10.0, None)]);
        assert_eq!((ed.pos, of(&p).len()), (1, 1));
        // nichts geändert: kein Schritt
        ed.set_guides(&mut p, &[g(0, true, 10.0, None)]);
        assert_eq!(ed.pos, 1);
        ed.undo(&mut p);
        assert_eq!(p.data, start);
        ed.redo(&mut p);
        assert_eq!(of(&p), vec![g(0, true, 10.0, None)]);
        let var = |e: &str| vec![Var { name: "rand".into(), expr: e.into() }];
        ed.set_vars(&mut p, &var("5"), None);
        ed.set_guides(&mut p, &[g(0, true, 10.0, Some("rand*2"))]);
        ed.set_vars(&mut p, &var("8"), None);
        assert_eq!(of(&p)[0].pos, 16.0);
        assert_eq!(uses(&p, "rand"), 1);
        // ein Schritt zurück holt Variable und Linie zusammen
        ed.undo(&mut p);
        assert_eq!((of(&p)[0].pos, Vars::of(&p).eval("rand")), (10.0, Ok(5.0)));
        ed.redo(&mut p);
        // Variable gelöscht: die Linie bleibt ohne Formel stehen
        ed.set_vars(&mut p, &[], Some("rand"));
        assert_eq!(of(&p), vec![g(0, true, 16.0, None)]);
    }

    #[test]
    fn removed_bed_takes_its_lines() {
        let mut p = Project::empty();
        p.add_bed();
        p.add_bed();
        let mut ed = Editor::new(1);
        ed.set_guides(&mut p, &[g(0, true, 1.0, None), g(1, true, 2.0, None), g(2, true, 3.0, None)]);
        let all = of(&p);
        crate::edit::tests::drop_bed(&mut p, &mut ed, 1);
        assert_eq!(of(&p), vec![g(0, true, 1.0, None), g(1, true, 3.0, None)]);
        ed.undo(&mut p);
        assert_eq!(of(&p), all);
        ed.undo(&mut p);
        assert!(of(&p).is_empty());
        ed.redo(&mut p);
        ed.redo(&mut p);
        assert_eq!(of(&p), vec![g(0, true, 1.0, None), g(1, true, 3.0, None)]);
    }

    /// auch −1000 und −100000 stehen mit ihrem Minus im linken Lineal; kurze Zahlen bleiben gleich groß
    #[test]
    fn long_numbers_fit_into_the_left_ruler() {
        let t = crate::slots::tests::app();
        let p = egui::Painter::new(t.ctx.clone(), egui::LayerId::background(), Rect::EVERYTHING);
        let wide = |v: f64| left_label(&p, v).size().x;
        for v in [-500.0, 1000.0, -1000.0, -2500.0, -12_000.0, -100_000.0, -12.25] {
            let w = wide(v);
            assert!(w > 8.0 && w <= LEFT - LABEL_GAP, "{v}: {w}");
        }
        assert_eq!(left_label(&p, -500.0).size().y, left_label(&p, 0.0).size().y);
    }

    #[test]
    fn rulers_take_the_mouse_only_at_the_edges() {
        let vr = Rect::from_min_size(pos2(10.0, 20.0), vec2(400.0, 300.0));
        assert_eq!(zone(vr, pos2(200.0, 25.0)), Some(Some(false)));
        assert_eq!(zone(vr, pos2(15.0, 200.0)), Some(Some(true)));
        assert_eq!(zone(vr, pos2(12.0, 22.0)), Some(None));
        assert_eq!(zone(vr, pos2(200.0, 200.0)), None);
        // Statuszeile unten gehört nicht zum Lineal
        assert_eq!(zone(vr, pos2(15.0, 315.0)), None);
    }

    #[test]
    fn texts_in_all_languages() {
        for (l, _) in crate::texts::LANGS {
            let t = crate::texts::Texts::new(l);
            for k in ["nat.gd.tip", "nat.gd.delete", "nat.gd.deleteAll", "nat.gd.hintRuler", "nat.gd.hintLine", "nat.gd.hintDrag", "nat.gd.full"] {
                assert!(t.has(k), "{l}: {k}");
            }
        }
    }
}
