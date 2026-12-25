//! FÄCHER SELBST EINTEILEN (Sortierkasten, Schmuckkästchen, loser Einsatz, Baukästen): kleiner Plan von oben, beim Schrank
//! von vorne. Ein Klick auf eine Wand nimmt das Stück weg oder setzt es wieder ein, Ziehen verschiebt die ganze Wand, ein
//! Klick in ein Fach wählt es aus (Baukästen); dazu Felder für genaue Größen in mm.
//! Rechnung: `cell_plan()` in core/src/boxgen.rs.
use super::boxkit::hint;
use super::{check, num, take_bool, take_text};
use crate::boxgen::{min_cell, CellPlan, WallOpts};
use crate::jsmath::js_round;
use crate::texts::Texts;
use crate::theme;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Stroke};
use serde_json::{json, Value};

/// so viele Fächer gibt es höchstens in einer Richtung (20 Wände)
const MAX_CELLS: usize = 21;
const MAX_OFF: usize = 6000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cells {
    /// eigene Größen (sonst gleich große Fächer)
    own: bool,
    /// Größen in mm von links und von vorne, 0 = teilt sich den Rest
    size: [Vec<f64>; 2],
    /// weggelassene Wandstücke („v1.2 h2.1“)
    off: String,
}

/// was in einem Fach des Plans steht
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Open,
    /// Einsatz mit Fächern, mit oder ohne eigenen Deckel (von oben)
    Tray { cols: usize, rows: usize, lid: bool },
    /// nur ein Deckel (von oben)
    Lid,
    /// Schublade mit Fächern nebeneinander (von vorne)
    Drawer(usize),
    /// Tür: Scharnier links, rechts oder zwei Türen (von vorne)
    Door(char),
    /// das Gewünschte passt nicht hinein
    Wrong,
}
/// ein Fach zum Anklicken: wo es liegt, aus welchen einzelnen Fächern es besteht, Zeichen, Name (zum Vorlesen)
pub struct Shown {
    pub at: crate::boxflat::Region,
    pub cells: Vec<[usize; 2]>,
    pub sign: Sign,
    pub name: String,
}
/// was der Plan außer den Wänden zeigt
#[derive(Default)]
pub struct Show {
    /// Schlüssel des Texts unter dem Plan (leer: vorne)
    pub foot: &'static str,
    pub cells: Vec<Shown>,
    pub sel: Option<usize>,
}

impl Cells {
    /// Werte für die Rechnung; None, wenn alles wie immer ist
    pub fn calc(&self) -> Option<WallOpts> {
        let [x, y] = if self.own { self.size.clone().map(|v| v.into_iter().take(MAX_CELLS).map(|v| if v.is_finite() { v.clamp(0.0, 1e5) } else { 0.0 }).collect()) } else { [vec![], vec![]] };
        let w = WallOpts { x, y, off: self.off.trim().to_string() };
        let plain = w.off.is_empty() && w.x.iter().chain(&w.y).all(|v| *v == 0.0);
        (!plain).then_some(w)
    }
    pub fn load(&mut self, s: &Value) {
        take_bool(s, "cellOwn", &mut self.own);
        for (k, v) in ["cellX", "cellY"].into_iter().zip(&mut self.size) {
            if let Some(a) = s.get(k).and_then(Value::as_array) {
                *v = a.iter().take(MAX_CELLS).map(|x| x.as_f64().filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(0.0)).collect();
            }
        }
        take_text(s, "wallsOff", &mut self.off, MAX_OFF);
    }
    pub fn save(&self, out: &mut Value) {
        for (k, v) in [("cellOwn", json!(self.own)), ("cellX", json!(self.size[0])), ("cellY", json!(self.size[1])), ("wallsOff", json!(self.off))] {
            out[k] = v;
        }
    }

    /// Wandstück weglassen oder wieder einsetzen
    fn flip(&mut self, piece: &str) {
        let had = self.off.split_whitespace().any(|t| t == piece);
        let mut left: Vec<&str> = self.off.split_whitespace().filter(|t| *t != piece).collect();
        if !had {
            left.push(piece);
        }
        self.off = left.join(" ");
    }
    /// Wand `i` (zwischen Fach i und i + 1) an die Stelle `to` schieben (von der Innenwand, ganze Millimeter für das Fach davor)
    fn shift(&mut self, axis: usize, i: usize, to: f64, sizes: &[f64], t: f64) {
        let start: f64 = sizes[..i].iter().map(|s| s + t).sum();
        let both = sizes[i] + sizes[i + 1];
        let low = min_cell(t).ceil();
        if both < 2.0 * low {
            return;
        }
        let a = js_round(to - t / 2.0 - start).clamp(low, both - low);
        if !self.own {
            // vorher gleich große Fächer: alte Zahlen gelten nicht mehr
            self.size = Default::default();
            self.own = true;
        }
        let v = &mut self.size[axis];
        v.resize(sizes.len(), 0.0);
        (v[i], v[i + 1]) = (a, js_round((both - a) * 100.0) / 100.0);
        if v.iter().all(|s| *s > 0.0) {
            v[sizes.len() - 1] = 0.0;
        }
    }

    /// Plan und Felder; `pl` gilt für die Werte vor diesem Bild
    pub fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, pl: &CellPlan) {
        if pl.xs.is_empty() && pl.ys.is_empty() {
            return;
        }
        self.plan_field(ui, tx, pl, &Show::default());
        self.size_fields(ui, tx, pl);
    }
    /// der Plan über beide Spalten; gibt das angeklickte Fach zurück
    pub fn plan_field(&mut self, ui: &mut egui::Ui, tx: &Texts, pl: &CellPlan, show: &Show) -> Option<usize> {
        let both = !pl.xs.is_empty() && !pl.ys.is_empty();
        let mut picked = None;
        let reset = super::form::wide(ui, "cell-plan", |ui| {
            let sizes = [pl.sizes(0), pl.sizes(1)];
            match draw(ui, tx, pl, show) {
                Some(Act::Flip(name)) if both => self.flip(&name),
                Some(Act::Shift(axis, i, to)) => self.shift(axis, i, to, &sizes[axis], pl.t),
                Some(Act::Pick(i)) => picked = Some(i),
                _ => {}
            }
            let gone = [&pl.walls.v, &pl.walls.h].iter().any(|l| l.iter().flatten().any(|s| !s));
            gone && ui.button(tx.t("box.cellReset")).clicked()
        });
        if reset {
            self.off.clear();
        }
        if !(pl.xs.is_empty() && pl.ys.is_empty()) {
            hint(ui, tx.t(if both { "box.cellTip" } else { "box.cellTipOne" }));
        }
        picked
    }
    /// genaue Größen der Fächer
    pub fn size_fields(&mut self, ui: &mut egui::Ui, tx: &Texts, pl: &CellPlan) {
        check(ui, tx.t("box.cellOwn"), &mut self.own);
        if self.own {
            for (axis, key, n) in [(0, "box.cellX", pl.xs.len() + 1), (1, "box.cellY", pl.ys.len() + 1)] {
                let v = &mut self.size[axis];
                if n > 1 && v.len() < n {
                    v.resize(n, 0.0);
                }
                for (i, v) in v.iter_mut().take(n).enumerate().filter(|_| n > 1) {
                    num(ui, tx.tv(key, &[("n", (i + 1).to_string())]), v, 0.0, 2000.0, 1.0, "mm");
                }
            }
            hint(ui, tx.t("box.cellRest"));
        }
    }

    /// Hinweise unter der Vorschau
    pub fn warnings(&self, tx: &Texts, pl: &CellPlan) -> Vec<String> {
        let mut out = vec![];
        if pl.fit.contains(&false) {
            out.push(tx.t("box.cellSkip"));
        }
        let hold = pl.walls.hold(pl.fixed);
        // nur in einer Richtung Fächer: beim Einsatz halten zwei Stege die Wände
        if !pl.xs.is_empty() && !pl.ys.is_empty() {
            if hold.alone > 0 {
                out.push(tx.tv("box.cellAlone", &[("n", hold.alone.to_string())]));
            }
            if hold.slides {
                out.push(tx.t("box.cellSlides"));
            }
        }
        out
    }
}

/// was im Plan passiert ist: Wandstück angeklickt, Wand gezogen (Richtung, Nummer, Stelle in mm), Fach angeklickt
pub enum Act {
    Flip(String),
    Shift(usize, usize, f64),
    Pick(usize),
}

/// Zeichen für den Inhalt eines Fachs
fn sign(p: &egui::Painter, at: Rect, s: Sign) {
    let line = Stroke::new(1.2, theme::MUTED);
    let edge = (at.width().min(at.height()) * 0.12).clamp(2.0, 6.0);
    let r = at.shrink(edge);
    if r.width() < 5.0 || r.height() < 4.0 {
        return;
    }
    let small = r.width().min(r.height());
    let frame = |r: Rect| p.rect(r, 1, theme::MUTED.gamma_multiply(0.16), line, egui::StrokeKind::Inside);
    let grid = |cols: usize, rows: usize| {
        for i in 1..cols {
            let x = r.left() + r.width() * i as f32 / cols as f32;
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], line);
        }
        for i in 1..rows {
            let y = r.top() + r.height() * i as f32 / rows as f32;
            p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], line);
        }
    };
    let hole = || p.circle(r.center(), (small * 0.14).clamp(1.5, 5.0), theme::BG_INPUT, line);
    let door = |r: Rect, left: bool| {
        frame(r);
        // zwei Linien von den Ecken am Scharnier zur Mitte der freien Kante, dort das Griffloch
        let (hinge, free) = if left { (r.left(), r.right()) } else { (r.right(), r.left()) };
        for y in [r.top(), r.bottom()] {
            p.line_segment([pos2(hinge, y), pos2(free, r.center().y)], Stroke::new(1.0, theme::MUTED.gamma_multiply(0.6)));
        }
        let k = (small * 0.08).clamp(1.2, 3.0);
        p.circle(pos2(free + if left { -2.5 * k } else { 2.5 * k }, r.center().y), k, theme::BG_INPUT, line);
    };
    match s {
        Sign::Open => {}
        Sign::Tray { cols, rows, lid } => {
            frame(r);
            grid(cols, rows);
            if lid {
                hole();
            }
        }
        Sign::Lid => {
            p.rect(r, 1, theme::MUTED.gamma_multiply(0.34), line, egui::StrokeKind::Inside);
            hole();
        }
        Sign::Drawer(cols) => {
            frame(r);
            let g = Rect::from_center_size(pos2(r.center().x, r.top() + r.height() * 0.3), vec2((r.width() * 0.3).min(22.0), (r.height() * 0.16).clamp(1.5, 5.0)));
            p.rect(g, 2, theme::BG_INPUT, Stroke::new(1.0, theme::MUTED), egui::StrokeKind::Inside);
            for i in 1..cols {
                let x = r.left() + r.width() * i as f32 / cols as f32;
                p.line_segment([pos2(x, r.center().y + r.height() * 0.1), pos2(x, r.bottom())], line);
            }
        }
        Sign::Door('b') => {
            let mid = r.center().x;
            door(Rect::from_min_max(r.min, pos2(mid - 0.8, r.bottom())), true);
            door(Rect::from_min_max(pos2(mid + 0.8, r.top()), r.max), false);
        }
        Sign::Door(c) => door(r, c != 'r'),
        Sign::Wrong => {
            for (a, b) in [(r.left_top(), r.right_bottom()), (r.left_bottom(), r.right_top())] {
                p.line_segment([a, b], Stroke::new(1.5, theme::WARNING));
            }
        }
    }
}

/// der Plan: Wände zum Anklicken und Ziehen, auf Wunsch die Fächer mit ihrem Inhalt
pub fn draw(ui: &mut egui::Ui, tx: &Texts, pl: &CellPlan, show: &Show) -> Option<Act> {
    let (top, side, below) = (15.0, 34.0, 15.0);
    let room = vec2(ui.available_width() - 2.0 * side, 190.0);
    let k = (room.x as f64 / pl.w).min(room.y as f64 / pl.d) as f32;
    if !(k.is_finite() && k > 0.0) {
        return None;
    }
    let size = vec2(pl.w as f32 * k, pl.d as f32 * k);
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + top + below), egui::Sense::hover());
    let r = Rect::from_min_size(pos2(all.center().x - size.x / 2.0, all.top() + top), size);
    // vorne ist unten
    let at = |x: f64, y: f64| pos2(r.left() + x as f32 * k, r.bottom() - y as f32 * k);
    let small = egui::FontId::proportional(10.5);
    let p = ui.painter().clone();
    p.rect(r, 2, theme::BG_INPUT, Stroke::new(3.0, theme::MUTED), egui::StrokeKind::Outside);
    p.text(pos2(r.center().x, r.bottom() + 4.0), Align2::CENTER_TOP, tx.t(if show.foot.is_empty() { "box.cellFront" } else { show.foot }), small.clone(), theme::MUTED);

    let sizes = [pl.sizes(0), pl.sizes(1)];
    let ends = |axis: usize| -> Vec<(f64, f64)> {
        let mut a = 0.0;
        sizes[axis].iter().map(|s| { let from = a; a += s + pl.t; (from, from + s) }).collect()
    };
    let (cx, cy) = (ends(0), ends(1));
    // lichte Größen: Breiten oben, Tiefen rechts
    let text = |mm: f64| crate::unitfld::fmt_len(mm, 1.0);
    for (a, b) in cx.iter().filter(|c| ((c.1 - c.0) as f32) * k > 20.0) {
        p.text(pos2(at((a + b) / 2.0, 0.0).x, r.top() - 4.0), Align2::CENTER_BOTTOM, text(b - a), small.clone(), theme::MUTED);
    }
    for (a, b) in cy.iter().filter(|c| ((c.1 - c.0) as f32) * k > 11.0) {
        p.text(pos2(r.right() + 5.0, at(0.0, (a + b) / 2.0).y), Align2::LEFT_CENTER, text(b - a), small.clone(), theme::MUTED);
    }

    let mut todo: Option<Act> = None;
    // Fächer zuerst: die Wände liegen darüber und fangen die Maus am Rand
    for (i, c) in show.cells.iter().enumerate() {
        let on = show.sel == Some(i);
        let of = |a: [usize; 2], b: [usize; 2]| Rect::from_two_pos(at(cx[a[0]].0, cy[a[1]].0), at(cx[b[0]].1, cy[b[1]].1));
        // ein Rechteck am Stück, sonst Fach für Fach
        let parts: Vec<Rect> = if c.at.rect { vec![of([c.at.c0, c.at.r0], [c.at.c1, c.at.r1])] } else { c.cells.iter().map(|q| of(*q, *q)).collect() };
        let resps: Vec<egui::Response> = parts.iter().enumerate().map(|(n, r)| ui.interact(*r, ui.scope_id().with(("cell-room", i, n)), egui::Sense::click())).collect();
        let hot = resps.iter().any(|r| r.hovered());
        for (r, resp) in parts.iter().zip(resps) {
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &c.name));
            if on || hot {
                p.rect_filled(r.expand(1.0), 2, theme::ACCENT.gamma_multiply(if on { 0.24 } else { 0.10 }));
            }
            if resp.on_hover_text(&c.name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                todo = Some(Act::Pick(i));
            }
        }
        sign(&p, parts[0], c.sign);
    }
    for (axis, lines, centres, cells) in [(0usize, &pl.walls.v, &pl.xs, &cy), (1, &pl.walls.h, &pl.ys, &cx)] {
        for (i, (line, &c)) in lines.iter().zip(centres).enumerate() {
            for (n, &here) in line.iter().enumerate() {
                // von Kreuzung zu Kreuzung, damit die Wände im Bild zusammenhängen
                let (from, to) = (cells[n].0 - if n > 0 { pl.t / 2.0 } else { 0.0 }, cells[n].1 + if n + 1 < line.len() { pl.t / 2.0 } else { 0.0 });
                let (a, b): (Pos2, Pos2) = if axis == 0 { (at(c, from), at(c, to)) } else { (at(from, c), at(to, c)) };
                let name = format!("{}{}.{}", if axis == 0 { 'v' } else { 'h' }, i + 1, n + 1);
                // Fangfläche: bis 7 Punkte neben der Wand, an den Kreuzungen etwas kürzer
                let near = (sizes[axis][i].min(sizes[axis][i + 1]) as f32 * k / 2.0 + 1.0).clamp(3.0, 7.0);
                let cut = ((b - a).length() * 0.2).min(5.0);
                let hit = Rect::from_two_pos(a, b);
                let hit = if axis == 0 { hit.expand2(vec2(near, -cut)) } else { hit.expand2(vec2(-cut, near)) };
                let resp = ui.interact(hit, ui.scope_id().with(("cell-wall", &name)), egui::Sense::click_and_drag());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, here, &name));
                let hot = resp.hovered() || resp.dragged();
                if here {
                    p.line_segment([a, b], Stroke::new(if hot { 5.0 } else { 3.5 }, if hot { theme::ACCENT_HOVER } else { theme::ACCENT }));
                } else {
                    let col: Color32 = if hot { theme::ACCENT_HOVER } else { theme::DIM };
                    p.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(if hot { 2.0 } else { 1.0 }, col), 4.0, 4.0));
                }
                if resp.clicked() {
                    todo = Some(Act::Flip(name));
                } else if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                    let mm = if axis == 0 { (q.x - r.left()) / k } else { (r.bottom() - q.y) / k };
                    todo = Some(Act::Shift(axis, i, mm as f64));
                }
                resp.on_hover_cursor(if axis == 0 { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
            }
        }
    }
    todo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxgen::{cell_plan, BoxOptions};

    fn plan(c: &Cells) -> CellPlan {
        cell_plan(&BoxOptions { w: 206.0, d: 106.0, h: 50.0, t: 3.0, finger: 9.0, kind: Some("tray".into()), nx: Some(1.0), ny: Some(2.0), walls: c.calc(), ..Default::default() }).unwrap()
    }

    /// One wall is moved: the two cells beside it change by whole millimetres, the others keep their size
    #[test]
    fn moving_a_wall_changes_two_cells() {
        let mut c = Cells::default();
        assert_eq!(c.calc(), None);
        let pl = plan(&c);
        c.shift(0, 0, 40.0, &pl.sizes(0), pl.t);
        let now = plan(&c).sizes(0);
        assert!((now[0] - 39.0).abs() < 1e-9, "{now:?}");
        // the last cell keeps its place up to the half wall by which equal walls differ from equal cells
        assert!((now[2] - pl.sizes(0)[2]).abs() < 2.0, "{now:?} {:?}", pl.sizes(0));
        // the second wall: now all sizes are set, the last cell gets the rest
        let pl = plan(&c);
        c.shift(0, 1, 100.0, &pl.sizes(0), pl.t);
        assert_eq!(c.size[0], vec![39.0, 57.0, 0.0]);
        let now = plan(&c).sizes(0);
        assert!((now[0] - 39.0).abs() < 1e-9 && (now[1] - 57.0).abs() < 1e-9 && (now.iter().sum::<f64>() - 194.0).abs() < 1e-9, "{now:?}");
        // never past the neighbour wall
        let pl = plan(&c);
        c.shift(0, 0, 500.0, &pl.sizes(0), pl.t);
        assert_eq!(plan(&c).fit, [true, true]);
        assert!(plan(&c).sizes(0).iter().all(|s| *s >= 3.0 - 1e-9));
        assert!(c.size[1].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn pieces_go_and_come_back_and_are_saved() {
        let mut c = Cells::default();
        c.flip("v1.2");
        c.flip("h1.3");
        let pl = plan(&c);
        assert_eq!((pl.walls.v[0][1], pl.walls.h[0][2]), (false, false));
        c.shift(1, 0, 30.0, &pl.sizes(1), pl.t);
        let mut v = json!({ "w": 1 });
        c.save(&mut v);
        let mut d = Cells::default();
        d.load(&serde_json::from_str(&v.to_string()).unwrap());
        assert_eq!((&d, v["w"].as_i64()), (&c, Some(1)));
        // junk is ignored
        d.load(&json!({ "cellX": ["a", -3, null, false], "cellY": 7, "wallsOff": 5 }));
        assert_eq!((d.size[0].clone(), d.size[1] == c.size[1], d.off == c.off), (vec![0.0; 4], true, true));
        c.flip("v1.2");
        assert_eq!(c.off, "h1.3");
        c.flip("h1.3");
        c.own = false;
        assert_eq!(c.calc(), None);
    }

    /// real clicks and pulls on the plan: a click removes the piece under the pointer, a pull moves the wall
    #[test]
    fn click_and_pull_in_the_window() {
        let tx = Texts::new("en");
        let ctx = egui::Context::default();
        // text that can be selected takes clicks too: here only the walls shall do so
        ctx.all_styles_mut(|s| s.interaction.selectable_labels = false);
        let mut c = Cells::default();
        let frame = |c: &mut Cells, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::Vec2::splat(700.0))), events, ..Default::default() };
            let mut wall = Rect::NOTHING;
            let _ = ctx.run_ui(input, |ui| {
                super::super::form::grid(ui, "cells-test", |ui| {
                    let pl = plan(c);
                    c.fields(ui, &tx, &pl);
                });
                wall = ui.ctx().viewport(|v| v.this_pass.widgets.layers().flat_map(|(_, l)| l.iter()).filter(|w| w.sense.senses_click() && w.sense.senses_drag()).map(|w| w.rect).min_by(|a, b| a.left().total_cmp(&b.left()).then(a.top().total_cmp(&b.top())))).unwrap_or(Rect::NOTHING);
            });
            wall
        };
        for _ in 0..3 {
            frame(&mut c, vec![]);
        }
        let first = frame(&mut c, vec![]);
        // the leftmost piece is the cross wall in the first column
        let at = first.center();
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(&mut c, vec![egui::Event::PointerMoved(at)]);
        frame(&mut c, vec![press(at, true)]);
        frame(&mut c, vec![press(at, false)]);
        assert_eq!(c.off, "h1.1");
        // pull it 30 points to the front: the front cells get flatter
        let to = at + vec2(0.0, 30.0);
        frame(&mut c, vec![press(at, true)]);
        for i in 1..=6 {
            frame(&mut c, vec![egui::Event::PointerMoved(at + vec2(0.0, 5.0 * i as f32))]);
        }
        frame(&mut c, vec![press(to, false)]);
        assert_eq!(c.off, "h1.1", "a pull is no click");
        assert!(c.own && c.size[1][0] < 45.0 && c.size[1][0] > 10.0, "{:?}", c.size);
    }
}
