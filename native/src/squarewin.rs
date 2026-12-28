//! RECHTEN WINKEL PRÜFEN (Extras → Prüfen, auch neben „Schritte/mm kalibrieren“): Fenster zur Rechnung core/src/squareness.rs.
//! Drei Punkte kommen als gewöhnliche Formen in die Zeichnung (Fräse: kleine Bohrungen, sonst Kreuze) und laufen wie jeder
//! Auftrag durch Prüfung und Start. Danach werden drei Abstände gemessen und eingetippt. Hier geht nichts an die Maschine.
use crate::gens::{form, num, stage};
use crate::jsmath::to_fixed;
use crate::project::MM_TO_PX;
use crate::settings::Settings;
use crate::shapes::Pt;
use crate::squareness::{self as sq, Bad, Found, Input};
use crate::texts::Texts;
use crate::theme::{self, ACCENT, BORDER, MUTED, SUCCESS, TEXT, WARNING};
use crate::unitfld::fmt_len_u;
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Stroke};
use serde_json::{json, Value};

pub const KEY: &str = "cnc_craft_squareness";
/// Abstand der Punkte vom Rand des Betts
const RIM: f64 = 10.0;
const MARK_DEPTH: f64 = -1.0;

/// gespeicherte Werte; was fehlt oder nicht stimmt, wird zur Vorgabe. Auch die Messwerte bleiben: zwischen dem Bohren und dem
/// Messen kann das Programm zu sein
pub fn load(saved: Option<&str>, bed: [f64; 2]) -> Input {
    let v: Value = saved.and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
    let n = |k: &str, d: f64, lo: f64, hi: f64| v[k].as_f64().filter(|x| x.is_finite()).unwrap_or(d).clamp(lo, hi);
    let [w, l] = sq::start(bed);
    Input {
        w: n("w", w, 30.0, 10000.0),
        l: n("l", l, 30.0, 10000.0),
        a: n("a", 0.0, 0.0, 20000.0),
        b: n("b", 0.0, 0.0, 20000.0),
        d: n("d", 0.0, 0.0, 20000.0),
        rails: n("rails", if bed[0].is_finite() { bed[0] } else { 500.0 }, 50.0, 10000.0),
        acc: n("acc", 0.5, 0.01, 5.0),
    }
}
pub fn stored(i: &Input) -> String {
    json!({ "w": i.w, "l": i.l, "a": i.a, "b": i.b, "d": i.d, "rails": i.rails, "acc": i.acc }).to_string()
}

/// passen die Punkte aufs Bett?
pub fn fits(i: &Input, bed: [f64; 2]) -> bool {
    i.w + 2.0 * RIM <= bed[0] + 1e-6 && i.l + 2.0 * RIM <= bed[1] + 1e-6
}

/// Die drei Punkte als Formen: Fräse = Bohrung 1 mm tief, sonst ein Kreuz aus zwei Linien (seine Mitte lässt sich gut messen)
pub fn marks(seed: &mut u64, i: &Input, mill: bool, layer: Option<&str>) -> Vec<Value> {
    let group = format!("g_{}", crate::edit::new_id(seed));
    let mut out = vec![];
    for [x, y] in [[0.0, 0.0], [i.w, 0.0], [0.0, i.l]] {
        let (x, y) = ((x + RIM) * MM_TO_PX, (y + RIM) * MM_TO_PX);
        if mill {
            let mut s = crate::edit::circle(seed, x, y, 1.5 * MM_TO_PX);
            s["millingMode"] = json!("drill");
            s["millingDepth"] = json!(MARK_DEPTH);
            out.push(s);
        } else {
            let r = 5.0 * MM_TO_PX;
            for d in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
                let (dx, dy) = (d.x as f64 * r, d.y as f64 * r);
                let mut s = crate::edit::polyline(seed, &[Pt { x: x - dx, y: y - dy }, Pt { x: x + dx, y: y + dy }], false, "on-line");
                if let Some(l) = layer {
                    s["laserLayerId"] = json!(l);
                }
                out.push(s);
            }
        }
    }
    for s in &mut out {
        s["groupId"] = json!(group);
    }
    out
}

/// Länge mit Einheit, wie eingestellt
fn mm(v: f64) -> String {
    fmt_len_u(v, 1.0)
}

/// Ergebnis und Hinweise unter dem Bild
pub fn notes(tx: &Texts, i: &Input, r: &Result<Found, Bad>) -> (Vec<String>, Vec<String>) {
    let f = match r {
        Err(Bad::Missing) => return (vec![tx.t("sqr.missing")], vec![]),
        Err(Bad::Wrong) => return (vec![], vec![tx.t("sqr.wrong")]),
        Ok(f) => f,
    };
    let mut info = vec![tx.tv("sqr.angle", &[("a", to_fixed(f.angle, 2)), ("d", mm(f.ideal))])];
    let mut warn = vec![];
    if f.fine() {
        info.push(tx.tv("sqr.fine", &[("s", mm(f.shift.abs())), ("u", mm(f.unsure))]));
    } else {
        let key = if f.shift > 0.0 { "sqr.back" } else { "sqr.front" };
        warn.push(tx.tv(key, &[("s", mm(f.shift.abs())), ("m", mm(f.per_m)), ("u", mm(f.unsure))]));
    }
    for (k, (axis, real, want)) in [("X", i.a, i.w), ("Y", i.b, i.l)].into_iter().enumerate() {
        if let Some(p) = f.scale[k] {
            let key = if p > 0.0 { "sqr.far" } else { "sqr.near" };
            warn.push(tx.tv(key, &[("x", axis.into()), ("p", to_fixed(p.abs(), 1)), ("r", mm(real)), ("w", mm(want))]));
        }
    }
    (info, warn)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    None,
    Close,
    Draw,
}

pub struct SquareWin {
    pub i: Input,
}

impl SquareWin {
    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts) {
        let i = &mut self.i;
        form::card_named(ui, tx.t("sqr.sec.points"), "squareCheck");
        num(ui, tx.t("sqr.w"), &mut i.w, 30.0, 10000.0, 10.0, "mm");
        num(ui, tx.t("sqr.l"), &mut i.l, 30.0, 10000.0, 10.0, "mm");
        form::card_named(ui, tx.t("sqr.sec.measured"), "lineDim");
        num(ui, tx.t("sqr.a"), &mut i.a, 0.0, 20000.0, 0.1, "mm");
        num(ui, tx.t("sqr.b"), &mut i.b, 0.0, 20000.0, 0.1, "mm");
        num(ui, tx.t("sqr.d"), &mut i.d, 0.0, 20000.0, 0.1, "mm");
        num(ui, tx.t("sqr.acc"), &mut i.acc, 0.01, 5.0, 0.05, "mm");
        form::card_named(ui, tx.t("sqr.sec.gantry"), "stretch");
        num(ui, tx.t("sqr.rails"), &mut i.rails, 50.0, 10000.0, 1.0, "mm");
    }

    /// `room`: passt aufs Bett; `free`: kein Auftrag läuft
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, room: bool, free: bool) -> Act {
        let (mut act, mut open) = (Act::None, true);
        crate::gens::big_window(ctx, tx.t("sqr.title"), "squareCheck", &mut open, |ui, body_h| {
            crate::gens::two_sides(
                ui,
                "squareCheck",
                body_h,
                Some(tx.t("sqr.desc")),
                self,
                |w, ui| w.fields(ui, tx),
                |w, ui| {
                    let r = sq::check(&w.i);
                    let (info, mut warn) = notes(tx, &w.i, &r);
                    if !room {
                        warn.push(tx.t("sqr.noRoom"));
                    }
                    if !free {
                        warn.push(tx.t("pnl.jobRuns"));
                    }
                    let n = stage::Notes::new(ui, &info, &warn, tx.t("sqr.hint"));
                    let (rect, _) = n.stage(ui);
                    stage::field(ui.painter(), rect);
                    picture(&ui.painter().with_clip_rect(rect), rect.shrink(14.0), tx, &w.i, &r);
                    ui.add_space(10.0);
                    n.show(ui);
                },
            );
            let (c, ok) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &tx.t("sqr.draw"), room && free, |_| {});
            if ok {
                act = Act::Draw;
            }
            if c {
                act = Act::Close;
            }
        });
        if !open || (act == Act::None && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            act = Act::Close;
        }
        act
    }
}

/// Pfeil von `a` nach `b`
fn arrow(p: &egui::Painter, a: Pos2, b: Pos2, st: Stroke) {
    p.line_segment([a, b], st);
    let d = (b - a).normalized();
    let k = vec2(-d.y, d.x);
    for s in [-1.0, 1.0] {
        p.line_segment([b, b - d * 9.0 + k * 5.5 * s], st);
    }
}

fn label(p: &egui::Painter, at: Pos2, text: String, col: Color32, size: f32) {
    let g = p.layout_no_wrap(text, FontId::proportional(size), col);
    let r = Align2::CENTER_CENTER.anchor_size(at, g.size());
    p.rect_filled(r.expand2(vec2(5.0, 2.0)), 4, theme::CANVAS_BG);
    p.galley(r.min, g, col);
}

/// Maschine von oben: zwei Schienen, das Portal und die drei Punkte. Die Schräge ist stark übertrieben, damit man sie sieht
fn picture(p: &egui::Painter, area: Rect, tx: &Texts, i: &Input, r: &Result<Found, Bad>) {
    let ratio = (i.l / i.w).clamp(0.45, 1.3) as f32;
    let w = (area.width() - 120.0).min((area.height() - 60.0) / ratio).max(80.0);
    let bed = Rect::from_center_size(area.center(), vec2(w, w * ratio));
    let lean = match r {
        Ok(f) if !f.fine() => 0.09 * f.shift.signum() as f32,
        _ => 0.0,
    };
    // Schienen in Y
    for x in [bed.left() - 16.0, bed.right() + 16.0] {
        p.line_segment([pos2(x, bed.top() - 12.0), pos2(x, bed.bottom() + 12.0)], Stroke::new(7.0, BORDER));
    }
    p.rect_stroke(bed, 4, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    let (x1, y1) = (bed.left() + bed.width() * 0.12, bed.bottom() - bed.height() * 0.14);
    let (dx, dy) = (bed.width() * 0.76, bed.height() * 0.72);
    let (p1, p3) = (pos2(x1, y1), pos2(x1, y1 - dy));
    let (p2, straight) = (pos2(x1 + dx, y1 - dx * lean), pos2(x1 + dx, y1));
    // Portal
    let mid = bed.center().y - bed.height() * 0.06;
    let half = bed.width() / 2.0 + 16.0;
    let (g1, g2) = (pos2(bed.center().x - half, mid + half * lean), pos2(bed.center().x + half, mid - half * lean));
    p.line_segment([g1, g2], Stroke::new(15.0, ACCENT.gamma_multiply(0.28)));
    if lean != 0.0 {
        // gestrichelt: so läge es gerade (die Seite von Punkt 1 bleibt, wo sie ist)
        p.extend(egui::Shape::dashed_line(&[g1, pos2(g2.x, g1.y)], Stroke::new(1.2, MUTED), 6.0, 5.0));
        p.extend(egui::Shape::dashed_line(&[p1, straight], Stroke::new(1.2, MUTED), 6.0, 5.0));
        let x = g2.x + 20.0;
        arrow(p, pos2(x, g2.y), pos2(x, g1.y), Stroke::new(2.5, WARNING));
        if let Ok(f) = r {
            let t = format!("{} {}", mm(f.shift.abs()), if f.shift > 0.0 { "Y−" } else { "Y+" });
            label(p, pos2((x + 4.0).min(area.right() - 36.0), if f.shift > 0.0 { g2.y - 16.0 } else { g2.y + 16.0 }), t, WARNING, 13.0);
        }
    }
    let col = match r {
        Ok(f) if f.fine() => SUCCESS,
        Ok(_) => WARNING,
        _ => ACCENT,
    };
    let len = |v: f64| if v > 0.0 { mm(v) } else { "?".into() };
    for (a, b, t) in [(p1, p2, len(i.a)), (p1, p3, len(i.b)), (p2, p3, len(i.d))] {
        p.line_segment([a, b], Stroke::new(1.8, col));
        label(p, a + (b - a) * 0.5, t, TEXT, 13.0);
    }
    for (q, n) in [(p1, "1"), (p2, "2"), (p3, "3")] {
        p.circle(q, 11.0, theme::CANVAS_BG, Stroke::new(2.0, col));
        p.text(q, Align2::CENTER_CENTER, n, FontId::proportional(13.0), TEXT);
    }
    // Achsen
    let o = pos2(bed.left() - 34.0, bed.bottom() + 18.0);
    let st = Stroke::new(1.5, MUTED);
    arrow(p, o, o + vec2(34.0, 0.0), st);
    arrow(p, o, o - vec2(0.0, 34.0), st);
    p.text(o + vec2(42.0, 0.0), Align2::LEFT_CENTER, "X", FontId::proportional(12.0), MUTED);
    p.text(o - vec2(0.0, 44.0), Align2::CENTER_CENTER, "Y", FontId::proportional(12.0), MUTED);
    if lean != 0.0 {
        p.text(pos2(area.right(), area.top()), Align2::RIGHT_TOP, tx.t("sqr.drawn"), FontId::proportional(11.0), MUTED);
    }
}

impl App {
    pub(crate) fn square_open(&mut self) {
        // an der Drehbank gibt es kein Bett mit X und Y
        if self.lathe_bed() {
            return self.log(self.tx.t("sqr.notLathe"));
        }
        self.ex.square = Some(SquareWin { i: load(Settings::load().get(KEY).as_deref(), self.project.bed) });
    }

    pub(crate) fn square_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.square.take() else { return };
        let free = !self.link.has_job() && !self.plot.sending();
        let room = fits(&w.i, self.project.bed);
        let act = w.ui(ctx, &self.tx, room, free);
        if act != Act::None {
            let mut own = crate::natstore::Store::load();
            own.set(KEY, stored(&w.i));
            if let Err(e) = own.save() {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
        }
        match act {
            Act::None => self.ex.square = Some(w),
            Act::Close => {}
            Act::Draw => {
                let mill = self.project.machine_mode(self.project.active) == "mill";
                let layer = self.project.cut_layer();
                let new = marks(&mut self.seed, &w.i, mill, layer.as_deref());
                self.ed.add(&mut self.project, new);
                self.refresh(true);
                self.st.page = crate::shell::Page::Design;
                self.log(self.tx.t(if mill { "sqr.drawnMill" } else { "sqr.drawnCross" }));
            }
        }
    }

    /// nur für Bilder (pagelook.rs): „back“, „front“, „ok“ = Beispiel-Messungen
    pub(crate) fn look_square(&mut self, what: &str) {
        self.square_open();
        let Some(w) = &mut self.ex.square else { return };
        let i = Input { w: 500.0, l: 400.0, a: 500.0, b: 400.0, rails: 700.0, ..w.i };
        w.i = match what {
            "back" => Input { d: 638.0, ..i },
            "front" => Input { a: 503.0, d: 645.2, ..i },
            "ok" => Input { d: 640.5, ..i },
            _ => return,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_stored_and_kept_in_their_limits() {
        let i = Input { w: 400.0, l: 250.0, a: 400.5, b: 249.0, d: 471.0, rails: 650.0, acc: 0.2 };
        assert_eq!(load(Some(&stored(&i)), [800.0, 600.0]), i);
        let d = load(None, [800.0, 600.0]);
        assert_eq!((d.w, d.l, d.a, d.rails, d.acc), (640.0, 480.0, 0.0, 800.0, 0.5));
        assert_eq!(load(Some(r#"{"w":-5,"a":"x","acc":90}"#), [800.0, 600.0]), Input { w: 30.0, acc: 5.0, ..d });
        assert!(fits(&d, [800.0, 600.0]) && !fits(&Input { w: 790.0, ..d }, [800.0, 600.0]));
    }

    #[test]
    fn the_answer_names_the_side_and_the_amount() {
        for lang in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let tx = Texts::new(lang);
            let i = Input { w: 400.0, l: 300.0, a: 400.0, b: 300.0, d: 0.0, rails: 600.0, acc: 0.5 };
            let say = |i: Input| notes(&tx, &i, &sq::check(&i));
            assert_eq!(say(i), (vec![tx.t("sqr.missing")], vec![]));
            assert_eq!(say(Input { d: 900.0, ..i }), (vec![], vec![tx.t("sqr.wrong")]));
            let (info, warn) = say(Input { d: 500.2, ..i });
            assert_eq!((info.len(), warn.len()), (2, 0), "{lang}");
            // Diagonale zu kurz: die Seite von Punkt 2 steht zu weit hinten
            let (_, short) = say(Input { d: 495.0, ..i });
            let (_, long) = say(Input { d: 505.0, ..i });
            assert!(short[0].contains("Y−") && short[0].contains('2') && short != long, "{lang} {short:?}");
            // 400 statt 390 gefahren: 2,6 % zu weit
            let (_, far) = say(Input { w: 390.0, d: 500.0, ..i });
            assert!(far.len() == 1 && far[0].contains("2.6"), "{lang} {far:?}");
        }
    }

    /// Punkte in der Zeichnung → G-Code: genau drei Bohrungen im gewünschten Abstand, 1 mm tief
    #[test]
    fn three_marks_in_the_right_places() {
        let i = Input { w: 400.0, l: 300.0, a: 0.0, b: 0.0, d: 0.0, rails: 600.0, acc: 0.5 };
        let mut seed = 7;
        let m = marks(&mut seed, &i, true, None);
        let at: Vec<[f64; 2]> = m.iter().map(|s| [s["x"].as_f64().unwrap() / MM_TO_PX, s["y"].as_f64().unwrap() / MM_TO_PX]).collect();
        assert_eq!(at, [[10.0, 10.0], [410.0, 10.0], [10.0, 310.0]]);
        assert!(m.iter().all(|s| s["groupId"] == m[0]["groupId"] && s["millingMode"] == "drill"));
        let mut p = crate::project::Project::empty();
        p.beds[0] = m;
        let st = Settings::from_map(Default::default());
        let tx = Texts::new("en");
        let g = crate::gcode::Job { project: &p, settings: &st, tx: &tx, grbl: None }.make().ok().and_then(|m| m.gcode).unwrap();
        let down: Vec<&str> = g.lines().filter(|l| l.starts_with("G1 Z-")).collect();
        assert!(down.len() == 3 && down.iter().all(|l| l.starts_with("G1 Z-1.000")), "{g}");
        for at in ["X10.000 Y10.000", "X410.000 Y10.000", "X10.000 Y310.000"] {
            assert_eq!(g.matches(at).count(), 1, "{at}\n{g}");
        }
        // sonst Kreuze: je zwei Linien, die sich in der Mitte treffen
        let c = marks(&mut seed, &i, false, Some("cut"));
        assert_eq!(c.len(), 6);
        assert!(c.iter().all(|s| s["laserLayerId"] == "cut" && s["millingMode"] == "on-line" && s["closed"] == false));
    }
}
