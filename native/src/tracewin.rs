//! SCHABLONE ABFAHREN (Extras → Vorbereiten): Mit den Pfeilen an die Ecken einer Schablone oder eines Reststücks fahren, jeden
//! Punkt übernehmen, fertig ist der Umriss (Rechnung: core/src/trace.rs). Er kommt an genau der Stelle in die Zeichnung, an der
//! das Teil auf der Maschine liegt, auf Wunsch auch als Platte, auf der nur noch innerhalb des Umrisses Platz ist.
//!
//! Gefahren wird nur mit den gewohnten Pfeilen (machtab.rs `jog_body`, mit all seinen Grenzen und dem Stopp); dieses Fenster
//! selbst schickt nichts an die Maschine, es liest nur die gemeldete Lage. Solange es offen ist, stehen die Pfeile nur hier:
//! zweimal gezeichnet, würde das eine Feld die Fahrt des anderen beenden.
use crate::gens::{check, form, pick, stage};
use crate::jsmath::to_fixed;
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes::Pt;
use crate::stockplate::{self, Plate};
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, ACCENT, BORDER, MUTED, SUCCESS, WARNING};
use crate::trace::{self, Mark};
use crate::unitfld::fmt_len_u;
use crate::App;
use eframe::egui::{self, vec2, Align2, FontId, Pos2, Rect, Stroke};
use serde_json::{json, Value};

const KINDS: [&str; 3] = ["shape", "line", "circle"];

pub struct TraceWin {
    pub kind: String,
    pub marks: Vec<Mark>,
    /// in die Zeichnung / als Platte
    pub draw: bool,
    pub plate: bool,
}
impl Default for TraceWin {
    fn default() -> Self {
        TraceWin { kind: "shape".into(), marks: vec![], draw: true, plate: false }
    }
}

/// Was aus den Punkten wird
#[derive(Clone, Debug, PartialEq)]
pub enum Made {
    /// noch so viele Punkte fehlen
    Missing(usize),
    /// keine brauchbare Form (Kreis: Punkte auf einer Geraden)
    Bad,
    Path(Vec<Pt>, bool),
    Circle(Pt, f64, f64),
}
impl Made {
    pub fn outline(&self) -> Option<Vec<Pt>> {
        match self {
            Made::Path(p, true) => Some(p.clone()),
            Made::Circle(c, r, _) => Some((0..180).map(|i| (i as f64 * 2.0).to_radians().sin_cos()).map(|(s, k)| Pt { x: c.x + r * k, y: c.y + r * s }).collect()),
            _ => None,
        }
    }
}

impl TraceWin {
    pub fn add(&mut self, p: Pt, round: bool) -> bool {
        if self.marks.iter().any(|m| (m.p.x - p.x).hypot(m.p.y - p.y) < trace::SAME) {
            return false;
        }
        self.marks.push(Mark { p, round });
        true
    }
    pub fn made(&self) -> Made {
        let need = if self.kind == "line" { 2 } else { 3 };
        if self.marks.len() < need {
            return Made::Missing(need - self.marks.len());
        }
        if self.kind == "circle" {
            return trace::circle(&self.marks.iter().map(|m| m.p).collect::<Vec<_>>()).map_or(Made::Bad, |(c, r, o)| Made::Circle(c, r, o));
        }
        let closed = self.kind == "shape";
        let p = trace::outline(&self.marks, closed);
        if closed && trace::area(&p) < 1.0 { Made::Bad } else { Made::Path(p, closed) }
    }

    /// Hinweise; `used` = so viel Prozent der jetzigen Platte sind schon verbraucht
    pub fn notes(&self, tx: &Texts, made: &Made, bed: [f64; 2], used: f64) -> (Vec<String>, Vec<String>) {
        let mm = |v: f64| fmt_len_u((v * 10.0).round() / 10.0, 1.0);
        let (mut info, mut warn) = (vec![], vec![]);
        info.push(tx.tv("trc.points", &[("n", self.marks.len().to_string())]));
        let b = match made {
            Made::Missing(n) => {
                info.push(tx.tv("trc.missing", &[("n", n.to_string())]));
                return (info, warn);
            }
            Made::Bad => {
                warn.push(tx.t("trc.bad"));
                return (info, warn);
            }
            Made::Path(p, closed) => {
                let b = trace::bounds(p);
                info.push(tx.tv("trc.size", &[("w", mm(b[2])), ("h", mm(b[3]))]));
                if *closed && trace::crosses(p, true) {
                    warn.push(tx.t("trc.crosses"));
                }
                b
            }
            Made::Circle(c, r, off) => {
                info.push(tx.tv("trc.circle", &[("d", mm(r * 2.0))]));
                if *off > 0.5 {
                    warn.push(tx.tv("trc.off", &[("d", mm(*off))]));
                }
                [c.x - r, c.y - r, r * 2.0, r * 2.0]
            }
        };
        if b[0] < -0.01 || b[1] < -0.01 || b[0] + b[2] > bed[0] + 0.01 || b[1] + b[3] > bed[1] + 0.01 {
            warn.push(tx.t("trc.offBed"));
        }
        if self.plate && self.kind != "line" && used > 0.0 {
            warn.push(tx.tv("trc.oldPlate", &[("p", to_fixed(used, 0))]));
        }
        (info, warn)
    }
}

/// Die Form für die Zeichnung
pub fn shape_of(seed: &mut u64, made: &Made, layer: Option<&str>) -> Option<Value> {
    let k = MM_TO_PX;
    let mut s = match made {
        Made::Path(p, closed) => crate::edit::polyline(seed, &p.iter().map(|q| Pt { x: q.x * k, y: q.y * k }).collect::<Vec<_>>(), *closed, if *closed { "outside" } else { "on-line" }),
        Made::Circle(c, r, _) => crate::edit::circle(seed, c.x * k, c.y * k, r * k),
        _ => return None,
    };
    if let Some(l) = layer {
        s["laserLayerId"] = json!(l);
    }
    Some(s)
}

/// Die Platte dazu: so groß wie der Umriss, alles außerhalb gilt als verbraucht. Die Dicke bleibt
pub fn plate_of(old: &Plate, outline: &[Pt], date: &str, label: &str) -> Option<Plate> {
    let b = trace::bounds(outline);
    let up = |v: f64| (v * 100.0).ceil() / 100.0;
    let mut p = old.new_own(up(b[2]), up(b[3]))?;
    p.set_pose(&json!({ "x": b[0], "y": b[1] }));
    p.used = trace::outside_cells(outline, p.x, p.y, p.cols, p.rows, p.cell);
    p.jobs = vec![json!({ "date": date, "label": label, "percent": (p.percent() * 10.0).round() / 10.0 })];
    Some(p)
}

/// Draufsicht: das Bett, die Punkte in Reihenfolge, der Umriss und wo die Maschine gerade steht
fn picture(p: &egui::Painter, area: Rect, w: &TraceWin, made: &Made, bed: [f64; 2], head: Option<Pt>) {
    // so nah wie möglich an Punkte und Maschine heran, aber nie enger als 60 mm
    let mut all: Vec<Pt> = w.marks.iter().map(|m| m.p).chain(head).collect();
    if let Some(o) = made.outline() {
        all.extend(o);
    }
    let v = if w.marks.is_empty() { [0.0, 0.0, bed[0], bed[1]] } else { trace::bounds(&all) };
    let (cx, cy) = (v[0] + v[2] / 2.0, v[1] + v[3] / 2.0);
    let k = (area.width() as f64 / v[2].max(60.0)).min(area.height() as f64 / v[3].max(60.0)) * 0.94;
    let at = |q: Pt| -> Pos2 { area.center() + vec2(((q.x - cx) * k) as f32, (-(q.y - cy) * k) as f32) };
    p.rect_stroke(Rect::from_two_pos(at(Pt { x: 0.0, y: 0.0 }), at(Pt { x: bed[0], y: bed[1] })), 2, Stroke::new(1.2, BORDER), egui::StrokeKind::Inside);
    let line = Stroke::new(2.0, ACCENT);
    match made {
        Made::Path(q, true) => _ = p.add(egui::Shape::closed_line(q.iter().map(|q| at(*q)).collect(), line)),
        Made::Path(q, false) => _ = p.add(egui::Shape::line(q.iter().map(|q| at(*q)).collect(), line)),
        Made::Circle(c, r, _) => _ = p.circle_stroke(at(*c), (r * k) as f32, line),
        _ => _ = p.add(egui::Shape::line(w.marks.iter().map(|m| at(m.p)).collect(), Stroke::new(1.2, MUTED))),
    }
    for (i, m) in w.marks.iter().enumerate() {
        let c = at(m.p);
        if m.round || w.kind == "circle" {
            p.circle_filled(c, 4.5, WARNING);
        } else {
            p.rect_filled(Rect::from_center_size(c, vec2(8.0, 8.0)), 1, WARNING);
        }
        p.text(c + vec2(8.0, -6.0), Align2::LEFT_BOTTOM, (i + 1).to_string(), FontId::proportional(12.5), theme::TEXT);
    }
    if let Some(h) = head {
        let c = at(h);
        for d in [vec2(9.0, 0.0), vec2(0.0, 9.0)] {
            p.line_segment([c - d, c + d], Stroke::new(1.8, SUCCESS));
        }
        p.circle_stroke(c, 5.0, Stroke::new(1.8, SUCCESS));
    }
}

#[derive(PartialEq)]
enum Act {
    None,
    Close,
    Apply,
}

impl App {
    pub(crate) fn trace_open(&mut self) {
        if self.lathe_bed() {
            return self.log(self.tx.t("trc.notLathe"));
        }
        self.ex.trace = Some(TraceWin::default());
    }

    /// Lage der Maschine auf der Zeichnung (mm), wie der Zeiger auf dem Bett; None = unbekannt
    fn trace_head(&self) -> Option<Pt> {
        let k = if self.link.inches() { 25.4 } else { 1.0 };
        let w = self.link.wpos.filter(|w| self.link.connected() && w[0].is_finite() && w[1].is_finite())?;
        let off = if self.project.laser_step() { crate::laserstep::Head::load(&Settings::load()).off } else { [0.0; 2] };
        let w = self.runner.drawn([w[0] * k + off[0], w[1] * k + off[1], 0.0]);
        Some(Pt { x: w[0], y: w[1] })
    }

    fn trace_fields(&mut self, ui: &mut egui::Ui, w: &mut TraceWin) {
        let still = self.link.state == "Idle" && !self.link.has_job() && !self.runner.busy() && !self.hold_active();
        let head = self.trace_head().filter(|_| still);
        let tx = &self.tx;
        form::card_named(ui, tx.t("trc.sec.what"), "traceShape");
        pick(ui, tx, "trc-kind", tx.t("trc.kind"), &mut w.kind, &KINDS, "trc.kind.");
        form::card_named(ui, tx.t("trc.sec.points"), "target");
        let mut take = None;
        form::wide(ui, "trc-take", |ui| {
            let full = ui.available_width();
            let mut button = |ui: &mut egui::Ui, kind: Btn, icon: &str, key: &str, can: bool| theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(full, 30.0)), Some(icon), &tx.t(key), can).clicked() && can;
            if w.kind == "circle" {
                if button(ui, Btn::Primary, "circle", "trc.take", head.is_some()) {
                    take = Some(true);
                }
            } else {
                if button(ui, Btn::Primary, "rect", "trc.corner", head.is_some()) {
                    take = Some(false);
                }
                if button(ui, Btn::Primary, "circle", "trc.round", head.is_some()) {
                    take = Some(true);
                }
            }
            if button(ui, Btn::Secondary, "undo", "trc.back", !w.marks.is_empty()) {
                w.marks.pop();
            }
        });
        form::note(ui, tx.t(if w.kind == "circle" { "trc.tipCircle" } else { "trc.tip" }), MUTED, true);
        form::card_named(ui, tx.t("rp.jog"), "pan");
        if let (Some(round), Some(p)) = (take, head) {
            if !w.add(p, round) {
                self.log(self.tx.t("trc.same"));
            }
        }
        if self.link.connected() {
            form::wide(ui, "trc-jog", |ui| {
                self.dro(ui);
                self.jog_body(ui);
            });
        } else {
            form::note(ui, self.tx.t("conn.connectFirst"), WARNING, true);
        }
        let tx = &self.tx;
        form::card_named(ui, tx.t("trc.sec.result"), "save");
        check(ui, tx.t("trc.draw"), &mut w.draw);
        if w.kind != "line" {
            check(ui, tx.t("trc.plate"), &mut w.plate);
            form::note(ui, tx.t("trc.plateTip"), MUTED, true);
        }
    }

    pub(crate) fn follow_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.trace.take() else { return };
        let (mut act, mut open) = (Act::None, true);
        let (bed, mode, active) = (self.project.bed, self.project.bed_mode(self.project.active).to_string(), self.project.active);
        let used = Plate::load(&Settings::load(), &mode, active, bed).map_or(0.0, |p| p.percent());
        let title = self.tx.t("trc.title");
        crate::gens::big_window(ctx, title, "traceShape", &mut open, |ui, body_h| {
            let desc = self.tx.t("trc.desc");
            let mut both = (&mut *self, &mut w);
            crate::gens::two_sides(
                ui,
                "traceShape",
                body_h,
                Some(desc),
                &mut both,
                |(a, w), ui| a.trace_fields(ui, w),
                |(a, w), ui| {
                    let made = w.made();
                    let (info, warn) = w.notes(&a.tx, &made, bed, used);
                    let n = stage::Notes::new(ui, &info, &warn, a.tx.t("trc.hint"));
                    let (rect, _) = n.stage(ui);
                    stage::field(ui.painter(), rect);
                    picture(&ui.painter().with_clip_rect(rect), rect.shrink(18.0), w, &made, bed, a.trace_head());
                    ui.add_space(10.0);
                    n.show(ui);
                },
            );
            let ready = !matches!(w.made(), Made::Missing(_) | Made::Bad) && (w.draw || (w.plate && w.kind != "line"));
            let (c, ok) = crate::pagelook::footer(ui, &self.tx.t("dlg.close"), &self.tx.t("trc.apply"), ready, |_| {});
            if ok {
                act = Act::Apply;
            }
            if c {
                act = Act::Close;
            }
        });
        // Esc hält eine Fahrt an und schließt erst danach das Fenster
        if !open || (act == Act::None && !self.hold_active() && self.link.state != "Jog" && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        match act {
            Act::None => self.ex.trace = Some(w),
            Act::Close => {}
            Act::Apply => self.trace_apply(&w, &mode),
        }
    }

    fn trace_apply(&mut self, w: &TraceWin, mode: &str) {
        let made = w.made();
        if let Some(o) = made.outline().filter(|_| w.plate) {
            let (active, bed) = (self.project.active, self.project.bed);
            let label = self.tx.t("trc.title");
            let new = Plate::load(&Settings::load(), mode, active, bed).and_then(|old| plate_of(&old, &o, &stockplate::now_iso(), &label));
            if let Some(p) = new {
                self.stock_store(&stockplate::key(mode, active), &p);
                self.log(self.tx.tv("trc.plateDone", &[("w", fmt_len_u(p.w, 1.0)), ("h", fmt_len_u(p.h, 1.0))]));
            }
        }
        if w.draw {
            let layer = self.project.cut_layer();
            if let Some(s) = shape_of(&mut self.seed, &made, layer.as_deref()) {
                self.ed.add(&mut self.project, vec![s]);
                self.refresh(false);
                self.st.page = crate::shell::Page::Design;
                self.log(self.tx.t("trc.done"));
            }
        }
    }

    /// nur für Bilder (pagelook.rs): ein halb rundes Reststück, „circle“ = Kreis aus drei Punkten
    pub(crate) fn look_trace(&mut self, what: &str) {
        self.trace_open();
        let Some(w) = &mut self.ex.trace else { return };
        let pts: &[(f64, f64, bool)] = if what == "circle" { &[(80.0, 60.0, true), (160.0, 90.0, true), (100.0, 150.0, true)] } else { &[(40.0, 30.0, false), (210.0, 30.0, false), (250.0, 90.0, true), (210.0, 150.0, false), (120.0, 170.0, false), (40.0, 120.0, false)] };
        for (x, y, r) in pts {
            w.add(Pt { x: *x, y: *y }, *r);
        }
        if what == "circle" {
            w.kind = "circle".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(kind: &str, pts: &[(f64, f64)]) -> TraceWin {
        let mut w = TraceWin { kind: kind.into(), ..Default::default() };
        for (x, y) in pts {
            assert!(w.add(Pt { x: *x, y: *y }, false));
        }
        w
    }

    #[test]
    fn points_become_a_shape_in_the_same_place() {
        let mut seed = 3;
        let w = win("shape", &[(10.0, 20.0), (110.0, 20.0), (110.0, 80.0)]);
        let s = shape_of(&mut seed, &w.made(), Some("L1")).unwrap();
        assert_eq!((s["type"].as_str(), s["closed"].as_bool(), s["points"][1]["x"].as_f64(), s["points"][2]["y"].as_f64(), s["laserLayerId"].as_str()), (Some("polyline"), Some(true), Some(220.0), Some(160.0), Some("L1")));
        // zweimal gedrückt zählt einmal
        let mut w = w;
        assert!(!w.add(Pt { x: 110.05, y: 80.0 }, true) && w.marks.len() == 3);
        let c = win("circle", &[(0.0, 50.0), (50.0, 100.0), (100.0, 50.0)]);
        let s = shape_of(&mut seed, &c.made(), None).unwrap();
        assert!((s["x"].as_f64().unwrap() - 100.0).abs() < 1e-9 && (s["w"].as_f64().unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(win("line", &[(0.0, 0.0)]).made(), Made::Missing(1));
        assert_eq!(win("circle", &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)]).made(), Made::Bad);
        assert_eq!(win("shape", &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)]).made(), Made::Bad);
    }

    #[test]
    fn a_remnant_becomes_a_plate_with_room_only_inside() {
        let mut old = Plate::blank(600.0, 400.0).unwrap();
        old.thick = 3.0;
        // Dreieck: die Hälfte des Rechtecks liegt daneben
        let w = win("shape", &[(50.0, 40.0), (250.0, 40.0), (50.0, 240.0)]);
        let p = plate_of(&old, &w.made().outline().unwrap(), "2026-12-24T00:00:00.000Z", "x").unwrap();
        assert_eq!((p.w, p.h, p.x, p.y, p.thick, p.own), (200.0, 200.0, 50.0, 40.0, 3.0, true));
        assert!((50.0..54.0).contains(&p.percent()), "{}", p.percent());
        // vorne links ist frei, hinten rechts nicht
        assert_eq!((p.used[0], *p.used.last().unwrap()), (0, 1));
        // gespeichert und wieder gelesen dasselbe
        let st = Settings::from_map([(stockplate::key("plasma", 0), p.to_text())].into_iter().collect());
        assert_eq!(Plate::load(&st, "plasma", 0, [600.0, 400.0]).unwrap().used, p.used);
    }

    #[test]
    fn texts_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            let bow = win("shape", &[(0.0, 0.0), (100.0, 100.0), (100.0, 0.0), (0.0, 101.0)]);
            let (_, warn) = TraceWin { plate: true, ..bow }.notes(&tx, &win("shape", &[(0.0, 0.0), (100.0, 100.0), (100.0, 0.0), (0.0, 101.0)]).made(), [90.0, 200.0], 12.0);
            assert_eq!(warn.len(), 3, "{lang}: {warn:?}");
            let off = win("circle", &[(0.0, 50.0), (50.0, 100.0), (100.0, 50.0), (50.0, 5.0)]);
            let (info, warn) = off.notes(&tx, &off.made(), [500.0, 500.0], 0.0);
            assert_eq!((info.len(), warn.len()), (2, 1), "{lang}");
            assert!(info.iter().chain(&warn).all(|t| !t.contains('{') && !t.starts_with("trc.")), "{lang}");
            for k in ["title", "desc", "hint", "kind", "kind.shape", "kind.line", "kind.circle", "sec.what", "sec.points", "sec.result", "take", "corner", "round", "back", "same", "tip", "tipCircle", "draw", "plate", "plateTip", "apply", "done", "plateDone", "notLathe", "jogThere"] {
                assert!(tx.has(&format!("trc.{k}")), "{lang}: trc.{k}");
            }
        }
    }
}
