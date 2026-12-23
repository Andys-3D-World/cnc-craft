//! TEIL LIEGT SCHIEF (Maschine → Fahren, Extras → Prüfen): Winkel aus zwei Punkten an einer Kante, danach dreht das Programm
//! jeden Auftrag beim Start um den Nullpunkt mit (Rechnung core/src/turnjob.rs, Start run.rs). Mit einem Taster misst
//! „Ecke + Winkel“ in probetab.rs dasselbe von selbst. Dieses Fenster fährt nichts: „Position lesen“ übernimmt nur die
//! gemeldete Lage. Der Winkel gilt, bis er hier auf 0 gesetzt oder das Programm beendet wird.
use crate::gens::{form, num, stage};
use crate::jsmath::to_fixed;
use crate::run::deg_text;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, ACCENT, BORDER, MUTED, SUCCESS, TEXT, WARNING};
use crate::turnjob::{self as tj, Bad};
use crate::unitfld::fmt_len_u;
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Stroke};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    None,
    Close,
    /// Position der Maschine als Punkt 1 oder 2 übernehmen
    Read(usize),
    Set,
}

#[derive(Default)]
pub struct TurnWin {
    pub p: [Option<(f64, f64)>; 2],
    pub deg: f64,
}

impl TurnWin {
    pub fn new(deg: f64) -> Self {
        TurnWin { p: [None; 2], deg }
    }

    /// Winkel aus den zwei Punkten; None = es fehlt noch einer
    fn measured(&self) -> Option<Result<f64, Bad>> {
        Some(tj::from_points(self.p[0]?, self.p[1]?))
    }

    /// Lage der Maschine als Punkt `k`; mit beiden Punkten gleich der Winkel
    pub fn put(&mut self, k: usize, at: (f64, f64)) {
        self.p[k] = Some(at);
        if let Some(Ok(w)) = self.measured() {
            self.deg = if w.abs() < tj::STRAIGHT { 0.0 } else { w };
        }
    }

    fn fields(&mut self, ui: &mut egui::Ui, tx: &Texts, can: bool) -> Act {
        let mut act = Act::None;
        form::card_named(ui, tx.t("turn.sec.points"), "lineDim");
        for k in 0..2 {
            ui.label(tx.t(&format!("turn.p{}", k + 1)));
            form::right(ui, |ui| {
                if ui.add_enabled(can, egui::Button::new(tx.t("pc.read"))).on_disabled_hover_text(tx.t("turn.readTip")).clicked() {
                    act = Act::Read(k);
                }
                let t = self.p[k].map_or("–".to_string(), |(x, y)| format!("X {}  Y {}", to_fixed(x, 2), to_fixed(y, 2)));
                ui.label(egui::RichText::new(t).color(if self.p[k].is_some() { TEXT } else { MUTED }).size(12.0));
            });
            ui.end_row();
        }
        form::card_named(ui, tx.t("turn.sec.angle"), "partTurn");
        num(ui, tx.t("turn.angle"), &mut self.deg, -tj::MAX_DEG, tj::MAX_DEG, 0.05, "°");
        act
    }

    /// Hinweise unter dem Bild: (Ergebnis, Warnung)
    pub fn notes(&self, tx: &Texts) -> (Vec<String>, Vec<String>) {
        match self.measured() {
            Some(Err(Bad::Close(d))) => return (vec![], vec![tx.tv("turn.close", &[("d", len(d)), ("m", len(tj::MIN_DIST))])]),
            Some(Err(Bad::Far(w))) => return (vec![], vec![tx.tv("turn.far", &[("deg", deg_text(w)), ("m", deg_text(tj::MAX_DEG))])]),
            _ => {}
        }
        if self.deg == 0.0 {
            return (vec![tx.t(if self.measured().is_some() { "turn.straight" } else { "turn.missing" })], vec![]);
        }
        let key = if self.deg > 0.0 { "turn.left" } else { "turn.right" };
        let off = 300.0 * self.deg.abs().to_radians().tan();
        (vec![tx.tv(key, &[("deg", deg_text(self.deg.abs())), ("s", len(off)), ("l", len(300.0))])], vec![])
    }

    /// `can`: verbunden und im Stillstand; `free`: kein Auftrag läuft; `now`: so wird gerade gedreht
    pub fn ui(&mut self, ctx: &egui::Context, tx: &Texts, can: bool, free: bool, now: f64) -> Act {
        let (mut act, mut open) = (Act::None, true);
        crate::gens::big_window(ctx, tx.t("turn.title"), "partTurn", &mut open, |ui, body_h| {
            let mut read = Act::None;
            crate::gens::two_sides(
                ui,
                "partTurn",
                body_h,
                Some(tx.t("turn.desc")),
                self,
                |w, ui| read = w.fields(ui, tx, can),
                |w, ui| {
                    let (info, mut warn) = w.notes(tx);
                    if !free {
                        warn.push(tx.t("pnl.jobRuns"));
                    }
                    let n = stage::Notes::new(ui, &info, &warn, tx.t("turn.hint"));
                    let (rect, _) = n.stage(ui);
                    stage::field(ui.painter(), rect);
                    picture(&ui.painter().with_clip_rect(rect), rect.shrink(14.0), tx, w);
                    ui.add_space(10.0);
                    n.show(ui);
                },
            );
            act = read;
            let ok = tx.t(if self.deg == 0.0 && now != 0.0 { "turn.off" } else { "turn.set" });
            let fine = !matches!(self.measured(), Some(Err(_))) && (self.deg != 0.0 || now != 0.0);
            let (c, k) = crate::pagelook::footer(ui, &tx.t("dlg.close"), &ok, fine && free, |_| {});
            if k {
                act = Act::Set;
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

/// Länge mit Einheit, wie eingestellt
fn len(v: f64) -> String {
    fmt_len_u(v, if v.fract() == 0.0 { 0.0 } else { 1.0 })
}

fn badge(p: &egui::Painter, q: Pos2, n: &str, col: Color32) {
    p.circle(q, 11.0, theme::CANVAS_BG, Stroke::new(2.0, col));
    p.text(q, Align2::CENTER_CENTER, n, FontId::proportional(13.0), TEXT);
}

/// Bett von oben: das Teil schief darauf, der Auftrag mitgedreht. Der Winkel ist übertrieben, damit man ihn sieht
fn picture(p: &egui::Painter, area: Rect, tx: &Texts, w: &TurnWin) {
    let wide = (area.width() - 80.0).min((area.height() - 70.0) * 1.5).max(90.0);
    let bed = Rect::from_center_size(area.center(), vec2(wide + 40.0, wide / 1.5 + 40.0));
    p.rect_stroke(bed, 4, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
    // Bild: Y zeigt nach unten, gegen den Uhrzeigersinn also negativ
    let shown = if w.deg == 0.0 { 0.0 } else { w.deg.signum() * w.deg.abs().clamp(5.0, 14.0) };
    let a = -(shown as f32).to_radians();
    let size = vec2(wide * 0.68, wide * 0.40);
    let mid = bed.center();
    let rot = |v: egui::Vec2| vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos());
    // Ecke vorne links = Nullpunkt
    let zero = mid + rot(vec2(-size.x / 2.0, size.y / 2.0));
    let at = |x: f32, y: f32| zero + rot(vec2(x * size.x, -y * size.y));
    let part: Vec<Pos2> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| at(x, y)).to_vec();
    p.add(egui::Shape::convex_polygon(part, Color32::from_rgb(0xdc, 0xb5, 0x7e), Stroke::new(1.6, Color32::from_rgb(0x6b, 0x4a, 0x24))));
    // der Auftrag: ein Rahmen mit Loch, parallel zum Teil
    let dark = Color32::from_rgb(0x3d, 0x2b, 0x16);
    let job: Vec<Pos2> = [(0.12, 0.16), (0.88, 0.16), (0.88, 0.84), (0.12, 0.84)].map(|(x, y)| at(x, y)).to_vec();
    p.add(egui::Shape::closed_line(job, Stroke::new(2.0, dark)));
    p.circle_stroke(at(0.5, 0.5), size.y * 0.17, Stroke::new(2.0, dark));
    let col = if w.deg == 0.0 { SUCCESS } else { WARNING };
    if shown != 0.0 {
        // gestrichelt: so läge die Kante gerade
        p.extend(egui::Shape::dashed_line(&[zero, zero + vec2(size.x, 0.0)], Stroke::new(1.4, MUTED), 6.0, 5.0));
        let r = size.x * 0.62;
        let arc: Vec<Pos2> = (0..=16).map(|i| a * i as f32 / 16.0).map(|t| zero + vec2(r * t.cos(), r * t.sin())).collect();
        p.add(egui::Shape::line(arc, Stroke::new(2.4, WARNING)));
        let t = format!("{}°", deg_text(w.deg));
        let at = zero + vec2((r + 34.0) * (a / 2.0).cos(), (r + 34.0) * (a / 2.0).sin() + if a < 0.0 { 16.0 } else { -16.0 });
        let g = p.layout_no_wrap(t, FontId::proportional(14.0), WARNING);
        let b = Align2::CENTER_CENTER.anchor_size(at, g.size());
        p.rect_filled(b.expand2(vec2(5.0, 2.0)), 4, theme::CANVAS_BG);
        p.galley(b.min, g, WARNING);
        p.text(pos2(area.right(), area.top()), Align2::RIGHT_TOP, tx.t("sqr.drawn"), FontId::proportional(11.0), MUTED);
    }
    // die zwei Punkte an der vorderen Kante
    badge(p, at(0.0, 0.0), "1", if w.p[0].is_some() { col } else { ACCENT });
    badge(p, at(0.94, 0.0), "2", if w.p[1].is_some() { col } else { ACCENT });
    p.text(zero + vec2(-16.0, 14.0), Align2::RIGHT_TOP, "X0 Y0", FontId::proportional(12.0), MUTED);
}

impl App {
    pub(crate) fn turn_open(&mut self) {
        if self.lathe_bed() {
            return self.log(self.tx.t("turn.notLathe"));
        }
        self.ex.turn = Some(TurnWin::new(self.runner.turn));
    }

    pub(crate) fn turn_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.ex.turn.take() else { return };
        let free = !self.link.has_job() && !self.runner.busy();
        let still = self.link.state.is_empty() || self.link.state == "Idle";
        let can = self.link.connected() && free && still && self.link.wpos.is_some();
        match w.ui(ctx, &self.tx, can, free, self.runner.turn) {
            Act::Close => return,
            Act::None => {}
            Act::Read(k) => {
                if let Some(at) = self.link.wpos.filter(|_| can) {
                    let k_mm = if self.link.inches() { 25.4 } else { 1.0 };
                    w.put(k, (at[0] * k_mm, at[1] * k_mm));
                }
            }
            Act::Set => {
                self.runner.turn = w.deg;
                self.log(if w.deg == 0.0 { self.tx.t("turn.isOff") } else { self.runner.turn_text(&self.tx) });
                return;
            }
        }
        self.ex.turn = Some(w);
    }

    /// „Teil liegt schief“ unter Position & Job; wird gedreht, steht der Winkel darüber und lässt sich gleich abschalten
    pub(crate) fn turn_row(&mut self, ui: &mut egui::Ui, w: f32) {
        if self.runner.turn != 0.0 {
            let t = self.runner.turn_text(&self.tx);
            ui.add(egui::Label::new(egui::RichText::new(t).font(theme::font(9.8, theme::W::Semi)).color(WARNING)).wrap());
            let free = !self.link.has_job() && !self.runner.busy();
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("undo"), &self.tx.t("turn.off"), free).clicked() && free {
                self.runner.turn = 0.0;
                self.log(self.tx.t("turn.isOff"));
            }
        }
        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("partTurn"), &self.tx.t("turn.btn"), true);
        if r.on_hover_text(self.tx.t("tip.cmd.partTurn")).clicked() {
            self.turn_open();
        }
    }

    /// nur für Bilder (pagelook.rs): Zahl = Winkel in Hundertstel Grad, „tab“ davor = nur im Reiter Maschine
    pub(crate) fn look_turn(&mut self, what: &str) {
        let (tab, n) = what.strip_prefix("tab").map_or((false, what), |n| (true, n));
        let deg = n.parse::<f64>().unwrap_or(0.0) / 100.0;
        if tab {
            self.runner.turn = deg;
            return;
        }
        self.turn_open();
        if let Some(w) = &mut self.ex.turn {
            let (s, c) = deg.to_radians().sin_cos();
            if deg != 0.0 {
                w.put(0, (0.0, 0.0));
                w.put(1, (240.0 * c, 240.0 * s));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_points_give_the_angle() {
        for (lang, _) in crate::texts::LANGS {
            let tx = Texts::new(lang);
            let mut w = TurnWin::new(0.0);
            assert_eq!(w.notes(&tx), (vec![tx.t("turn.missing")], vec![]));
            w.put(0, (0.0, 0.0));
            assert_eq!(w.deg, 0.0);
            // 200 nach rechts, 3,5 nach hinten: 1,00°
            w.put(1, (200.0, 3.5));
            assert!((w.deg - 1.0026).abs() < 1e-3, "{}", w.deg);
            let (info, warn) = w.notes(&tx);
            assert!(info[0].contains("1.00") && info[0].contains("300 mm") && info[0].contains("5.2 mm") && warn.is_empty(), "{lang}: {info:?}");
            // andersherum: eigener Satz
            let left = info[0].clone();
            w.put(1, (200.0, -3.5));
            assert!(w.deg < 0.0 && w.notes(&tx).0[0] != left);
            // gerade
            w.put(1, (200.0, 0.02));
            assert_eq!((w.deg, w.notes(&tx)), (0.0, (vec![tx.t("turn.straight")], vec![])));
            // zu nah und viel zu schief: Warnung, der Winkel bleibt
            w.put(1, (12.0, 0.0));
            assert!(w.notes(&tx).1[0].contains("12"), "{lang}");
            w.put(1, (100.0, 60.0));
            assert!(w.notes(&tx).1[0].contains("30.96") && w.deg == 0.0, "{lang}: {:?}", w.notes(&tx));
        }
    }
}
