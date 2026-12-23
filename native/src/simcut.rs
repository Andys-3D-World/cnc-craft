//! SCHNITTANSICHT DER SIMULATION: das Material an einer Ebene durchschneiden und hineinsehen, dazu das Profil mit Maßen.
//!
//! Geschnitten wird das gezeigte Raster (simmatview.rs), nicht die Rechnung: Was vor der Ebene liegt, fällt weg, die
//! Schnittwand sind dann die Seitenwände, die das Netz ohnehin zeichnet. Nur Anzeige – nichts geht an die Maschine.
use crate::simmatview::Snap;
use crate::theme::{self, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Stroke};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    /// Ebene quer zur X-Achse (Blick von rechts), sonst quer zur Y-Achse (Blick von vorn)
    pub x: bool,
    /// Stelle auf dem Rohteil, 0 … 1
    pub at: f64,
}
impl Default for Section {
    fn default() -> Self {
        Section { x: false, at: 0.5 }
    }
}

impl Section {
    /// nur gefräst und flach: Laser und Plasma schneiden durch, die Drehachse hat keinen ebenen Schnitt
    pub fn fits(s: &Snap) -> bool {
        s.kind == 0 && s.cyl.is_none()
    }
    /// das Raster ohne den Teil vor der Ebene
    pub fn cut(&self, mut s: Snap) -> Snap {
        if !Section::fits(&s) || s.nx < 3 || s.ny < 3 {
            return s;
        }
        let n = if self.x { s.nx } else { s.ny };
        let k = ((self.at.clamp(0.0, 1.0) * n as f64).round() as usize).clamp(2, n - 2);
        if self.x {
            // von links bis zur Ebene
            s.v = s.v.chunks(s.nx).flat_map(|r| r[..k].iter().copied()).collect();
            s.nx = k;
        } else {
            // von der Ebene bis hinten
            s.v.drain(..k * s.nx);
            s.ny -= k;
            s.y0 += k as f64 * s.cell;
        }
        s
    }
    /// Lage der Ebene (mm) im schon geschnittenen Raster
    pub fn place(&self, s: &Snap) -> f64 {
        if self.x { s.x0 + s.nx as f64 * s.cell } else { s.y0 }
    }
    /// Höhen entlang der Schnittwand: Stelle (mm), Höhe (mm, 0 = Oberseite)
    pub fn profile(&self, s: &Snap) -> Vec<[f64; 2]> {
        let low = -s.t;
        if self.x {
            (0..s.ny).map(|j| [s.y0 + (j as f64 + 0.5) * s.cell, (s.v[j * s.nx + s.nx - 1] as f64).max(low)]).collect()
        } else {
            (0..s.nx).map(|i| [s.x0 + (i as f64 + 0.5) * s.cell, (s.v[i] as f64).max(low)]).collect()
        }
    }
}

const SIZE: [f32; 2] = [380.0, 96.0];

impl App {
    /// Kasten unten rechts in der Ansicht: Richtung, Stelle, Profil mit Maßen unter der Maus
    pub(crate) fn sim_cut_box(&mut self, ui: &mut egui::Ui, r: Rect) {
        let Some(mut c) = self.sim.section else { return };
        let Some(s) = self.sim.mat_snap().filter(|s| Section::fits(s)) else { return };
        let tx = &self.tx;
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique("sim-cut")).order(egui::Order::Middle).pivot(Align2::RIGHT_BOTTOM).fixed_pos(r.max - vec2(12.0, 12.0));
        area.show(ui.ctx(), |ui| {
            egui::Frame::new().fill(theme::BG_PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(8).inner_margin(10).show(ui, |ui| {
                ui.set_width(SIZE[0]);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tx.t("sct.title")).font(theme::font(11.0, W::Bold)).color(theme::TEXT));
                    ui.add_space(6.0);
                    for (x, k) in [(false, "sct.alongX"), (true, "sct.alongY")] {
                        ui.radio_value(&mut c.x, x, tx.t(k));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        close = ui.small_button("✕").on_hover_text(tx.t("dlg.close")).clicked();
                    });
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = SIZE[0] - 96.0;
                    ui.add(egui::Slider::new(&mut c.at, 0.0..=1.0).show_value(false));
                    ui.label(RichText::new(format!("{} {} mm", if c.x { "X" } else { "Y" }, crate::jsmath::to_fixed(c.place(&s), 1))).font(theme::mono(10.0)).color(theme::MUTED));
                });
                draw(ui, tx, &c, &s);
            });
        });
        self.sim.section = (!close).then_some(c);
    }
}

fn draw(ui: &mut egui::Ui, tx: &crate::texts::Texts, c: &Section, s: &Snap) {
    let pts = c.profile(s);
    let (r, resp) = ui.allocate_exact_size(vec2(SIZE[0], SIZE[1]), egui::Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, 4.0, Color32::from_rgb(0x0e, 0x0e, 0x12));
    let (Some(a), Some(b)) = (pts.first(), pts.last()) else { return };
    let (x0, x1, t) = (a[0], b[0].max(a[0] + 1e-6), s.t.max(1e-6));
    let g = r.shrink2(vec2(8.0, 14.0));
    // Höhe überzeichnet, damit flache Taschen zu sehen sind
    let at = |q: [f64; 2]| pos2(g.left() + ((q[0] - x0) / (x1 - x0)) as f32 * g.width(), g.top() + (-q[1] / t) as f32 * g.height());
    let wood = Color32::from_rgb(0xc8, 0x9a, 0x5e);
    // ein Streifen je Bildpunkt: die tiefste Stelle zählt, sonst verschwänden schmale Nuten
    let wide = g.width().max(1.0) as usize;
    for k in 0..wide {
        let (i0, i1) = (k * pts.len() / wide, ((k + 1) * pts.len()).div_ceil(wide).min(pts.len()));
        let z = pts[i0.min(pts.len() - 1)..i1.max(i0 + 1).min(pts.len())].iter().map(|q| q[1]).fold(0.0, f64::min);
        if z > -t + 0.01 {
            let x = g.left() + k as f32 + 0.5;
            p.line_segment([pos2(x, g.top() + (-z / t) as f32 * g.height()), pos2(x, g.bottom())], Stroke::new(1.3, wood));
        }
    }
    for (y, v) in [(g.top(), 0.0), (g.bottom(), -t)] {
        p.line_segment([pos2(g.left(), y), pos2(g.right(), y)], Stroke::new(1.0, theme::BORDER));
        let (align, dy) = if v == 0.0 { (Align2::LEFT_BOTTOM, -1.0) } else { (Align2::LEFT_TOP, 1.0) };
        p.text(pos2(g.left(), y + dy), align, format!("Z {}", crate::jsmath::to_fixed(v, 1)), theme::mono(8.5), theme::DIM);
    }
    let Some(m) = resp.hover_pos() else {
        p.text(pos2(g.right(), r.top() + 2.0), Align2::RIGHT_TOP, tx.t("sct.hint"), theme::font(8.8, W::Regular), theme::DIM);
        return;
    };
    let i = (((m.x - g.left()) / g.width()).clamp(0.0, 1.0) * (pts.len() - 1) as f32).round() as usize;
    let q = pts[i];
    let spot = at(q);
    p.line_segment([pos2(spot.x, r.top()), pos2(spot.x, r.bottom())], Stroke::new(1.0, theme::ACCENT));
    p.circle_filled(spot, 3.0, theme::ACCENT);
    let text = if q[1] <= -t + 0.01 {
        tx.tv("sct.through", &[("a", if c.x { "Y" } else { "X" }.into()), ("p", crate::jsmath::to_fixed(q[0], 1))])
    } else {
        tx.tv("sct.at", &[("a", if c.x { "Y" } else { "X" }.into()), ("p", crate::jsmath::to_fixed(q[0], 1)), ("z", crate::jsmath::to_fixed(q[1], 2)), ("r", crate::jsmath::to_fixed(t + q[1], 2))])
    };
    p.text(pos2(g.right(), r.top() + 2.0), Align2::RIGHT_TOP, text, theme::mono(9.0), theme::TEXT);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 8 × 6 Zellen zu 1 mm, 4 dick: Nut 2 tief in Spalte 3, Loch in Zeile 4 der Spalte 6
    fn snap() -> Snap {
        let mut v = vec![0f32; 48];
        (0..6).for_each(|j| v[j * 8 + 3] = -2.0);
        v[4 * 8 + 6] = -9.0;
        Snap { kind: 0, nx: 8, ny: 6, x0: 10.0, y0: 20.0, cell: 1.0, t: 4.0, cut: 0.0, v, full: (8, 6, 1.0), warnings: vec![], cyl: None, plate: None, map: None, version: 1 }
    }

    #[test]
    fn the_front_part_goes_and_the_profile_shows_the_heights() {
        let c = Section { x: false, at: 4.0 / 6.0 };
        let s = c.cut(snap());
        assert_eq!((s.nx, s.ny, s.y0, s.v.len()), (8, 2, 24.0, 16));
        assert_eq!(c.place(&s), 24.0);
        let p = c.profile(&s);
        // Nut bei x 13,5; Loch bei 16,5 bis zur Unterseite, nicht tiefer
        assert_eq!((p[3], p[6], p[0]), ([13.5, -2.0], [16.5, -4.0], [10.5, 0.0]));
        let c = Section { x: true, at: 0.5 };
        let s = c.cut(snap());
        assert_eq!((s.nx, s.ny, s.x0, c.place(&s)), (4, 6, 10.0, 14.0));
        assert!(c.profile(&s).iter().all(|q| q[1] == -2.0) && c.profile(&s)[0][0] == 20.5);
    }

    #[test]
    fn the_ends_stay_and_other_jobs_are_left_alone() {
        for at in [-1.0, 0.0, 1.0, 5.0] {
            for x in [false, true] {
                let s = Section { x, at }.cut(snap());
                assert!(s.nx >= 2 && s.ny >= 2 && s.v.len() == s.nx * s.ny, "{at} {x}");
            }
        }
        let laser = Snap { kind: 1, ..snap() };
        assert_eq!(Section::default().cut(laser).ny, 6);
    }
}
