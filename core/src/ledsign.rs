//! LED-SCHILD: Scheibe aus Acryl mit Gravur, die von einem LED-Streifen im Sockel beleuchtet wird. Der Sockel besteht aus
//! Schichten: Boden, Rinne für den Streifen mit Auslass für das Kabel, darüber der Schlitz, in dem die Scheibe steht.
//! Die Unterkante des Fußes liegt genau über der Rinne, das Licht geht von unten in die Kante.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, slot, union, XY};
use crate::polyclip::Multi;

pub const SHAPES: [&str; 4] = ["rect", "arch", "round", "hexagon"];
/// Holz rund um Schlitz und Rinne
pub const MIN_WALL: f64 = 5.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    pub w: f64,
    pub h: f64,
    pub radius: f64,
    /// Scheibe: Dicke; Sockel: Dicke einer Schicht, Tiefe von vorn nach hinten
    pub ta: f64,
    pub tb: f64,
    pub base: f64,
    pub play: f64,
    /// so tief steckt die Scheibe mindestens im Sockel
    pub deep: f64,
    /// LED-Streifen: Breite und Höhe mit Luft; Kabel
    pub strip: f64,
    pub led_h: f64,
    pub cable: f64,
    pub tool: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Sign {
    /// Scheibe: y = 0 ist die Oberkante des Sockels, x = 0 die Mitte
    pub plate: Multi,
    /// Platz für die Gravur
    pub free: [f64; 4],
    /// Schichten von unten nach oben: Name (floor, channel, slot), Fläche; Mitte bei 0, 0
    pub layers: Vec<(&'static str, Multi)>,
    pub foot: f64,
    pub depth: f64,
    /// Sockel: Länge
    pub len: f64,
    /// dünnste Wand neben der Rinne
    pub wall: f64,
    pub height: f64,
}

pub fn sign(o: &Opts) -> Result<Sign, String> {
    let (w, tb) = (o.w, o.tb);
    let top = (o.deep / tb).ceil().max(1.0) as usize;
    let channel = (o.led_h / tb - 1e-9).ceil().max(1.0) as usize;
    let depth = top as f64 * tb;
    let foot = match o.shape.as_str() {
        "round" => w * 0.5,
        "hexagon" => w * 0.42,
        _ => w * 0.75,
    };
    let (m, body, free, height): (f64, Vec<XY>, [f64; 4], f64) = {
        let m = (w * 0.06).max(5.0);
        match o.shape.as_str() {
            "round" => {
                // unten so abgeschnitten, dass die Kante etwas breiter ist als der Fuß
                let r = w / 2.0;
                let c = (r * r - (foot / 2.0 + 5.0).min(r * 0.95).powi(2)).sqrt();
                let q = r * std::f64::consts::FRAC_1_SQRT_2;
                (m, circle([0.0, c], r), [-q, c - q * 0.8, q, c + q * 0.8], c + r)
            }
            "hexagon" => {
                // Spitzen links und rechts, unten eine gerade Kante
                let (r, k) = (w / 2.0, w / 2.0 * 3f64.sqrt() / 2.0);
                (m, vec![[-r / 2.0, 0.0], [r / 2.0, 0.0], [r, k], [r / 2.0, 2.0 * k], [-r / 2.0, 2.0 * k], [-r, k]], [-r * 0.68, k * 0.45, r * 0.68, k * 1.55], 2.0 * k)
            }
            "arch" => {
                let r = (w / 2.0).min(o.h - 5.0);
                let n = crate::flatkit::steps(r) / 2;
                let mut p = vec![[-w / 2.0, 0.0], [w / 2.0, 0.0]];
                // flacher Bogen, wenn das Schild niedriger als breit ist
                p.extend((0..=n).map(|i| std::f64::consts::PI * i as f64 / n as f64).map(|a| [w / 2.0 * a.cos(), o.h - r + r * a.sin()]));
                p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
                (m, p, [-w / 2.0 + m, m, w / 2.0 - m, o.h - r * 0.45], o.h)
            }
            _ => (m, round_rect(-w / 2.0, 0.0, w / 2.0, o.h, o.radius), [-w / 2.0 + m, m, w / 2.0 - m, o.h - m], o.h),
        }
    };
    let _ = m;
    let mut plate = area_of(body);
    // gerade Unterkante, auch bei runden Ecken neben dem Fuß genug Fläche
    plate = cut(plate, &[rect(-w, -w, w, 0.0)])?;
    plate = union(plate, &[rect(-foot / 2.0, -depth, foot / 2.0, (o.h * 0.1).clamp(1.0, 5.0))])?;

    let gw = o.strip + 1.0;
    let wall = (o.base - gw.max(o.ta + o.play)) / 2.0;
    let len = foot + o.play + 2.0 * wall.max(MIN_WALL);
    let outline = || area_of(round_rect(-len / 2.0, -o.base / 2.0, len / 2.0, o.base / 2.0, (o.base / 4.0).min(10.0)));
    let l = foot + o.play;
    let mut layers = vec![("floor", outline())];
    // Rinne und Kabel-Auslass nach hinten (oben in der Zeichnung) in einem Stück
    let c = (o.cable + 0.5).max(o.tool);
    let run = union(area_of(slot(-l / 2.0, -gw / 2.0, l / 2.0, gw / 2.0, o.tool, [false; 4])), &[rect(-c / 2.0, 0.0, c / 2.0, o.base)])?;
    for _ in 0..channel {
        layers.push(("channel", cut(outline(), &[run.clone()])?));
    }
    let g = o.ta + o.play;
    let hole = area_of(slot(-l / 2.0, -g / 2.0, l / 2.0, g / 2.0, o.tool, [true; 4]));
    for _ in 0..top {
        layers.push(("slot", cut(outline(), &[hole.clone()])?));
    }
    Ok(Sign { plate, free, layers, foot, depth, len, wall, height })
}

/// Punkte so vergrößern und schieben, dass sie mittig in `free` liegen
pub fn fit(pts: &[Vec<XY>], free: [f64; 4]) -> Vec<Vec<XY>> {
    let b = pts.iter().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    if !(w > 0.0 && h > 0.0) {
        return vec![];
    }
    let k = ((free[2] - free[0]) / w).min((free[3] - free[1]) / h);
    let c = [(free[0] + free[2]) / 2.0, (free[1] + free[3]) / 2.0];
    pts.iter().map(|r| r.iter().map(|q| [c[0] + (q[0] - (b[0] + b[2]) / 2.0) * k, c[1] + (q[1] - (b[1] + b[3]) / 2.0) * k]).collect()).collect()
}

#[cfg(test)]
pub(crate) fn defaults() -> Opts {
    Opts { shape: "rect".into(), w: 150.0, h: 120.0, radius: 10.0, ta: 3.0, tb: 4.0, base: 40.0, play: 0.2, deep: 12.0, strip: 10.0, led_h: 4.0, cable: 5.0, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, wood};

    #[test]
    fn the_foot_reaches_down_to_the_light() {
        for shape in SHAPES {
            let o = Opts { shape: shape.into(), ..defaults() };
            let s = sign(&o).unwrap();
            assert_eq!((s.plate.len(), s.plate[0].len()), (1, 1), "{shape} ein Stück");
            let b = span(&s.plate);
            // 12 mm = 3 Schichten zu 4 mm
            assert!((b[1] + 12.0).abs() < 1e-6 && (b[2] - 75.0).abs() < 0.02, "{shape} {b:?}");
            assert!((b[3] - s.height).abs() < 0.02);
            // Boden, eine Rinne (4 mm hoch), drei Schlitz-Schichten
            assert_eq!(s.layers.iter().map(|l| l.0).collect::<Vec<_>>(), ["floor", "channel", "slot", "slot", "slot"]);
            assert!(s.layers.iter().all(|l| l.1.len() == 1), "{shape}: jede Schicht ein Stück");
            assert!(s.free[0] > b[0] && s.free[1] > 0.0 && s.free[2] < b[2] && s.free[3] < b[3]);
        }
    }

    #[test]
    fn slot_and_channel_have_the_right_size() {
        let o = defaults();
        let s = sign(&o).unwrap();
        // Fuß 0,75 · 150 = 112,5; Wand (40 − 11) / 2 = 14,5; Sockel 112,5 + 0,2 + 29
        assert!((s.foot - 112.5).abs() < 1e-9 && (s.wall - 14.5).abs() < 1e-9 && (s.len - 141.7).abs() < 1e-9);
        let full = wood(&s.layers[0].1);
        assert!((full - wood(&s.layers[2].1) - 112.7 * 3.2).abs() < 1e-3);
        // Rinne 112,7 × 11 und Kabel 5,5 breit bis zum Rand: 20 − 5,5 = 14,5 lang
        assert!((full - wood(&s.layers[1].1) - 112.7 * 11.0 - 5.5 * 14.5).abs() < 1e-3);
        // Fräser: Schlitz bekommt runde Ecken nach außen
        let m = sign(&Opts { tool: 2.0, ..o }).unwrap();
        assert!(wood(&m.layers[2].1) < wood(&s.layers[2].1));
        assert_eq!(m.layers[1].1.len(), 1);
    }

    #[test]
    fn text_is_fitted_into_the_free_space() {
        let r = fit(&[vec![[0.0, 0.0], [10.0, 0.0], [10.0, 2.0], [0.0, 2.0]]], [-50.0, 10.0, 50.0, 60.0]);
        assert_eq!(r[0], [[-50.0, 25.0], [50.0, 25.0], [50.0, 45.0], [-50.0, 45.0]]);
        assert!(fit(&[], [0.0; 4]).is_empty());
    }
}
