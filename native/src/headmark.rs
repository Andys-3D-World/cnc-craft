//! MASCHINEN-ZEIGER AUF DEM BETT (Issue 24): rotes Fadenkreuz dort, wo die Maschine gerade steht – wie das
//! Maschinen-Fadenkreuz der alten App (liveMachinePos in src/render.ts, set_crosshair in src-ui/lib.rs). Es folgt der
//! gemeldeten Werkstück-Lage (WPos) der ausgewählten Maschine, also auch beim Fahren von Hand, im Job und im 3D-Entwurf.
//! Nur Anzeige: hier wird nichts geschickt.
//!
//! Ohne Verbindung oder ohne gemeldete Lage gibt es keinen Zeiger – ein Kreuz, das stehen bleibt, sähe nach einer
//! Maschine aus. Ebenso auf Drehbank-Betten (die Zeichnung zeigt dort Z und Radius) und bei Meldung in Zoll ($13=1).
use crate::theme;
use eframe::egui::{self, vec2, Color32, Pos2, Rect, Stroke};

/// Kreis und Kreuz des Zeigers (Bildschirm-Punkte)
const R: f32 = 6.0;
const L: f32 = 12.0;

/// Lage des Zeigers in mm auf dem Bett; None = keinen zeigen
pub fn head_at(connected: bool, wpos: Option<[f64; 3]>, inches: bool, bed_mode: &str) -> Option<[f64; 2]> {
    if !connected || inches || bed_mode == "lathe" {
        return None;
    }
    wpos.map(|w| [w[0], w[1]]).filter(|w| w.iter().all(|v| v.is_finite()))
}

fn cross(p: &egui::Painter, o: Pos2, r: f32, l: f32, st: Stroke) {
    p.circle_stroke(o, r, st);
    p.line_segment([o - vec2(l, 0.0), o + vec2(l, 0.0)], st);
    p.line_segment([o - vec2(0.0, l), o + vec2(0.0, l)], st);
}

/// Nullpunkt-Marke: klein und grau mit Punkt, damit sie niemand für die Maschine hält
pub fn zero_mark(p: &egui::Painter, o: Pos2) {
    let st = Stroke::new(1.2, theme::LABEL);
    p.circle_filled(o, 2.5, theme::LABEL);
    p.line_segment([o - vec2(8.0, 0.0), o + vec2(8.0, 0.0)], st);
    p.line_segment([o - vec2(0.0, 8.0), o + vec2(0.0, 8.0)], st);
}

impl crate::App {
    pub(crate) fn head_overlay(&self, p: &egui::Painter, vr: Rect) {
        let mode = self.project.bed_mode(self.project.active);
        let Some(w) = head_at(self.link.connected(), self.link.wpos, self.link.inches(), &mode) else { return };
        // Schritt 2 (laserstep.rs): dort, wohin der Laser zeigt, nicht die Spindel daneben
        let off = if self.project.laser_step() { crate::laserstep::Head::load(&crate::settings::Settings::load()).off } else { [0.0; 2] };
        // liegt das Teil schief, zurückgedreht: die Zeichnung ist das Teil (run.rs)
        let w = self.runner.drawn([w[0] + off[0], w[1] + off[1], 0.0]);
        let px = crate::project::MM_TO_PX;
        let o = self.view.to_screen(vr, (w[0] * px) as f32, (w[1] * px) as f32);
        if !o.x.is_finite() || !o.y.is_finite() || !vr.expand(L).contains(o) {
            return;
        }
        // dunkler Saum: auf hellem Holz und auf roten Laser-Linien bleibt der Zeiger sichtbar
        cross(p, o, R, L + 1.0, Stroke::new(4.0, Color32::from_black_alpha(150)));
        cross(p, o, R, L, Stroke::new(1.8, theme::BED_EDGE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::texts::Texts;
    use std::time::{Duration, Instant};

    #[test]
    fn shown_only_where_it_is_true() {
        let w = Some([12.5, -3.0, 5.0]);
        assert_eq!(head_at(true, w, false, "laser"), Some([12.5, -3.0]));
        assert_eq!(head_at(true, w, false, "mill"), Some([12.5, -3.0]));
        assert_eq!(head_at(false, w, false, "laser"), None);
        assert_eq!(head_at(true, None, false, "laser"), None);
        assert_eq!(head_at(true, w, true, "laser"), None);
        assert_eq!(head_at(true, w, false, "lathe"), None);
        assert_eq!(head_at(true, Some([f64::NAN, 0.0, 0.0]), false, "laser"), None);
    }

    /// der Fall aus Issue 24: ein Pfeil-Schritt bewegt den Zeiger, und zwar um das Werkstück-Maß (Nullpunkt versetzt)
    #[test]
    fn follows_a_jog_on_the_fake_board() {
        let (_b, r, w) = Board::start([-50.0, -40.0, 0.0], [-60.0, -60.0, 0.0], Box::new(|_| false));
        let mut l = Link::default();
        l.attach(r, w);
        let tx = Texts::new("en");
        let at = |l: &Link| head_at(l.connected(), l.wpos, l.inches(), "laser");
        let until = |l: &mut Link, want: [f64; 2]| {
            let t0 = Instant::now();
            loop {
                let _ = l.poll(&tx);
                if at(l).is_some_and(|p| (p[0] - want[0]).abs() < 1e-3 && (p[1] - want[1]).abs() < 1e-3) {
                    break;
                }
                assert!(t0.elapsed() < Duration::from_secs(10), "{:?} statt {want:?}", at(l));
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        until(&mut l, [10.0, 20.0]);
        l.send("$J=G21 G91 X10.000 F6000").unwrap();
        until(&mut l, [20.0, 20.0]);
        l.send("$J=G21 G91 Y-5.000 F6000").unwrap();
        until(&mut l, [20.0, 15.0]);
        l.close_blocking();
        assert_eq!(at(&l), None);
    }
}
