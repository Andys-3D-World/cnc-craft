//! BLAUES BAND DER DREHACHSE AUF DER ZEICHENFLÄCHE (drawRotaryBand in rotary.ts): zeigt beim Zeichnen, was einmal um das Teil
//! herum passt, bei eckigen Teilen jede Fläche mit ihrem A-Winkel. Gerechnet in core/src/rotaryband.rs.
use crate::gcodesteps::Rotary;
use crate::rotaryband::{self, Band};
use crate::settings::Settings;
use crate::theme::{self, W};
use crate::App;
use eframe::egui::{self, pos2, Color32, Pos2, Rect, Shape, Stroke};
use std::cell::RefCell;
use std::time::{Duration, Instant};

const RELOAD: Duration = Duration::from_millis(1500);
const LINE: Color32 = Color32::from_rgba_unmultiplied_const(77, 171, 247, 217);
const FILL: Color32 = Color32::from_rgba_unmultiplied_const(77, 171, 247, 18);
const CORNER: Color32 = Color32::from_rgba_unmultiplied_const(77, 171, 247, 46);
const INK: Color32 = Color32::from_rgba_unmultiplied_const(77, 171, 247, 242);
/// Linien und Schrift auf hellem Grund: dunkler, sonst kaum zu lesen
const PALE: Color32 = Color32::from_rgb(20, 96, 176);
/// Statuszeile am unteren Rand der Zeichenfläche
const STATUS: f32 = 22.0;
/// so viel Platz braucht eine Zeile Schrift (Punkte)
const ROW: f32 = 14.0;

struct Shown {
    at: Instant,
    key: (u64, usize, String, [f64; 2]),
    band: Option<(Rotary, Band)>,
}
thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
}

/// Drehachse an und das Bett für Laser oder Fräse: nur dort rechnet CNC Craft den G-Code um (gcode.rs)
fn load(st: &Settings, mode: &str, bed: [f64; 2]) -> Option<(Rotary, Band)> {
    let r = Rotary::load(st);
    if !r.on || !matches!(mode, "mill" | "laser") {
        return None;
    }
    let ay = r.along == "y";
    let b = rotaryband::band(&r.stock, ay, r.reverse, bed[usize::from(ay)])?;
    Some((r, b))
}

/// Gestrichelte Linie, nur der sichtbare Teil: weit hineingezoomt wären es sonst Zehntausende Striche.
/// Der Anfang rückt um ganze Strich-Längen, damit die Striche beim Schieben an ihrem Platz bleiben
fn dashes(a: Pos2, b: Pos2, view: Rect, on: f32, off: f32, st: Stroke) -> Vec<Shape> {
    let (d, len) = (b - a, a.distance(b));
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (from, dir, lo, hi) in [(a.x, d.x, view.min.x, view.max.x), (a.y, d.y, view.min.y, view.max.y)] {
        if dir.abs() < 1e-6 {
            if from < lo || from > hi {
                return vec![];
            }
            continue;
        }
        let (p, q) = ((lo - from) / dir, (hi - from) / dir);
        t0 = t0.max(p.min(q));
        t1 = t1.min(p.max(q));
    }
    // auch bei Zahlen, die keine sind
    if !(len > 0.0 && t1 > t0) {
        return vec![];
    }
    let step = on + off;
    let from = (t0 * len / step).floor() * step / len;
    Shape::dashed_line(&[a + d * from, a + d * t1], st, on, off)
}

/// Ist das Band gerade da? (Stand vom letzten `band_overlay`)
pub fn shown() -> bool {
    SHOWN.with(|s| s.borrow().as_ref().is_some_and(|x| x.band.is_some()))
}

impl App {
    /// Schild „Drehachse an · ausschalten“ (layerwin.rs, canvas_chips): Ein Rohr-Generator schaltet die Achse ein, und die
    /// Einstellung bleibt nach dem Neustart. Ohne den Knopf dort sieht das Band aus wie etwas, das nicht mehr weggeht (Issue #46)
    pub(crate) fn rotary_off(&mut self) {
        let mut v = crate::rpjob::rotary_load(&Settings::load());
        v["on"] = false.into();
        crate::rpanel::store_keys(self, &[("cnc_craft_rotary", v.to_string())]);
        self.log(self.tx.t("rot.offDone"));
    }

    /// über dem Raster malen (shell.rs canvas)
    pub(crate) fn band_overlay(&self, p: &egui::Painter, vr: Rect) {
        let (bed, mm) = (self.project.active, self.project.bed);
        let key = (crate::natstore::rev(), bed, self.project.machine_mode(bed).to_string(), mm);
        SHOWN.with(|s| {
            let mut s = s.borrow_mut();
            if !s.as_ref().is_some_and(|x| x.key == key && x.at.elapsed() < RELOAD) {
                let band = load(&Settings::load(), &key.2, mm);
                *s = Some(Shown { at: Instant::now(), key, band });
            }
            if let Some((r, b)) = s.as_ref().and_then(|x| x.band.as_ref()) {
                self.paint_band(p, vr, r, b);
            }
        });
    }

    fn paint_band(&self, p: &egui::Painter, vr: Rect, r: &Rotary, b: &Band) {
        // Entwurf in 3D gibt es mit Drehachse nicht (design3d.rs), er schließt sich beim nächsten Bild
        if self.view.d3.is_some() {
            return;
        }
        let k = crate::project::MM_TO_PX;
        let scr = |q: [f64; 2]| self.view.to_screen(vr, (q[0] * k) as f32, (q[1] * k) as f32);
        let shape = |l: &[[f64; 2]], c| Shape::convex_polygon(l.iter().map(|q| scr(*q)).collect(), c, Stroke::NONE);
        p.add(shape(&b.area, FILL));
        p.extend(b.corners.iter().map(|c| shape(c, CORNER)));
        let pale = self.light() || self.a2.mat_view.is_some();
        let (line, ink) = if pale { (PALE, PALE) } else { (LINE, INK) };
        let st = Stroke::new(1.4, line);
        for e in &b.edges {
            p.extend(dashes(scr(e[0]), scr(e[1]), vr, 8.0, 5.0, st));
        }
        if let Some(m) = b.middle {
            p.extend(dashes(scr(m[0]), scr(m[1]), vr, 3.0, 4.0, st));
        }

        // Beschriftung: nur im freien Teil der Zeichenfläche (ohne Lineale und Statuszeile), auch wenn das Band weiter reicht
        let tx = &self.tx;
        let ay = r.along == "y";
        let edge = if self.view.rulers { [crate::guides::LEFT, crate::guides::TOP] } else { [0.0; 2] };
        let free = Rect::from_min_max(vr.min + egui::Vec2::from(edge), pos2(vr.max.x, vr.max.y - STATUS));
        let galley = |text: String| p.layout_no_wrap(text, theme::font(9.6, W::Semi), ink);
        // stehend, von unten nach oben gelesen: `low` = Ecke links unten
        let upright = |low: Pos2, g| p.add(egui::epaint::TextShape::new(low, g, ink).with_angle(-std::f32::consts::FRAC_PI_2));
        // Flächen: am Ende des Betts, dort liegt selten eine Zeichnung darüber
        let end = scr(b.area[2]);
        for f in &b.faces {
            let q = |u: f64| scr(rotaryband::at(ay, 0.0, u));
            let (mid, room) = (q((f.from + f.to) / 2.0), q(f.from).distance(q(f.to)));
            if room < ROW {
                continue;
            }
            let g = galley(tx.tv("rot.bandFace", &[("k", f.k.to_string()), ("a", crate::view2d::fix(f.a, 0))]));
            let (w, h) = (g.size().x, g.size().y);
            if ay {
                upright(pos2(mid.x - h / 2.0, end.y.max(free.min.y) + w + 6.0), g);
            } else {
                p.galley(pos2(end.x.min(free.max.x) - w - 6.0, mid.y - h / 2.0), g, ink);
            }
        }
        if b.faces.is_empty() {
            let mm = |v: f64| crate::view2d::fix(v, 2);
            let s = &r.stock;
            let g = galley(if s.shape == "cone" {
                tx.tv("rot.bandCone", &[("d0", mm(s.d0)), ("d1", mm(s.d1)), ("l", mm(s.cone_len))])
            } else {
                tx.tv("rot.band", &[("c", crate::jsmath::to_fixed(crate::rotarystock::perimeter(s), 1)), ("d", mm(s.diameter))])
            });
            // außen am Rand des Bands, ohne Platz dort innen
            let (q, h) = (scr(b.top), g.size().y);
            if ay {
                let x = if q.x + h + 3.0 > free.max.x { free.max.x.min(q.x) - h - 3.0 } else { q.x + 3.0 };
                upright(pos2(x, q.y.min(free.max.y) - 6.0), g);
            } else {
                let y = if q.y - h - 2.0 < free.min.y { free.min.y.max(q.y) + 2.0 } else { q.y - h - 2.0 };
                p.galley(pos2(q.x.max(free.min.x) + 6.0, y), g, ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_for_laser_and_mill_with_the_axis_on() {
        let st = |v: &str| Settings::from_map([("cnc_craft_rotary".to_string(), v.to_string())].into_iter().collect());
        let on = st(r#"{"on":true,"diameter":50,"along":"y"}"#);
        for (mode, want) in [("laser", true), ("mill", true), ("plasma", false), ("lathe", false), ("plotter", false)] {
            assert_eq!(load(&on, mode, [300.0, 200.0]).is_some(), want, "{mode}");
        }
        assert!(load(&st(r#"{"on":false,"diameter":50}"#), "laser", [300.0, 200.0]).is_none());
        // entlang Y zählt die Tiefe des Betts
        assert_eq!(load(&on, "laser", [300.0, 200.0]).unwrap().1.area[1], [0.0, 200.0]);
    }

    #[test]
    fn dashes_stay_in_view_and_in_place() {
        let view = Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 600.0));
        let st = Stroke::new(1.4, LINE);
        let ends = |l: &[Shape]| l.iter().map(|s| if let Shape::LineSegment { points, .. } = s { *points } else { panic!() }).collect::<Vec<_>>();
        // weit hineingezoomt: nur so viele Striche, wie zu sehen sind
        let l = ends(&dashes(pos2(-130_000.0, 50.0), pos2(130_000.0, 50.0), view, 8.0, 5.0, st));
        assert!((60..=64).contains(&l.len()), "{}", l.len());
        assert!(l[0][0].x <= 0.0 && l[l.len() - 1][1].x >= 780.0);
        // ganz im Bild: wie eine gewöhnliche gestrichelte Linie
        let (a, b) = (pos2(10.0, 10.0), pos2(300.0, 200.0));
        assert_eq!(ends(&dashes(a, b, view, 8.0, 5.0, st)), ends(&Shape::dashed_line(&[a, b], st, 8.0, 5.0)));
        // daneben oder ohne Länge: nichts
        assert!(dashes(pos2(-50.0, 10.0), pos2(-5.0, 10.0), view, 8.0, 5.0, st).is_empty());
        assert!(dashes(a, a, view, 8.0, 5.0, st).is_empty() && dashes(pos2(f32::NAN, 0.0), b, view, 8.0, 5.0, st).is_empty());
    }
}
