//! GARTENSTECKER: Schild mit Spitze zum Einstecken, eins je Name, auf Wunsch mit einer Figur obendrauf – oder nur die Figur auf einem
//! Stab. Die Schrift wird graviert oder durchgeschnitten; durchgeschnitten halten Stege die Mitte von O und A.
//! Mitte des Schilds = (0, 0), die Spitze zeigt nach unten.
use crate::flatkit::{area_of, cut, moved, round_rect, soften, span, thinnest, union, XY};
use crate::letterstencil::hold;
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const SHAPES: [&str; 4] = ["plate", "oval", "leaf", "arrow"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    /// Rand um die Schrift
    pub margin: f64,
    pub radius: f64,
    /// Stab: Länge, Breite; zwei bei breiten Schildern
    pub spike: f64,
    pub sw: f64,
    pub two: bool,
    /// Figur (Ø 1) und ihre Größe; `only` = kein Schild, nur die Figur
    pub motif: Vec<XY>,
    pub size: f64,
    pub only: bool,
    pub open: bool,
    pub link: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stake {
    pub area: Multi,
    pub marks: Multi,
    pub loose: usize,
    pub thin: Option<(f64, XY)>,
    pub size: XY,
}

/// Umriss um ein Schriftfeld mit den halben Maßen `a`, `b` (Rand schon dabei)
fn outline(shape: &str, a: f64, b: f64, r: f64) -> Vec<XY> {
    match shape {
        "oval" => {
            // die Ecken des Felds liegen auf der Ellipse
            let (ea, eb) = (a * 1.3, b / (1.0 - 1.0 / 1.69_f64).sqrt());
            let n = crate::flatkit::steps(ea.max(eb));
            (0..n).map(|i| 2.0 * PI * i as f64 / n as f64).map(|q| [ea * q.cos(), eb * q.sin()]).collect()
        }
        "leaf" => {
            // zwei Bögen mit Spitzen links und rechts, ganz leicht gerundet
            let la = a * 1.45;
            let lb = b / (1.0 - (a / la).powi(2));
            let n = 60;
            let up = |i: usize| { let x = la - 2.0 * la * i as f64 / n as f64; [x, lb * (1.0 - (x / la).powi(2))] };
            let mut p: Vec<XY> = (0..n).map(up).collect();
            p.extend((0..n).map(|i| up(i)).map(|q| [-q[0], -q[1]]));
            soften(&p, 1.0, 0.0)
        }
        "arrow" => soften(&[[-a, -b], [a, -b], [a + b, 0.0], [a, b], [-a, b]], r.min(b * 0.6).max(0.3), 0.0),
        _ => round_rect(-a, -b, a, b, r.min(b * 0.98)),
    }
}

/// `text` = Fläche der Schrift (beliebige Lage, schon in der richtigen Größe), `wide`, `high` = Schriftfeld, für alle Schilder gleich
pub fn stake(o: &Opts, text: &Multi, wide: f64, high: f64) -> Result<Stake, String> {
    let sw = o.sw.max(o.tool);
    let mut out = Stake::default();
    let tip = (sw * 0.18).clamp(1.0, 3.0);
    // Stab von y0 nach unten, das letzte Drittel läuft spitz zu
    let rod = |x: f64, top: f64, y0: f64| {
        let end = y0 - o.spike;
        let k = y0 - o.spike * 0.62;
        let p = [[x - sw / 2.0, top], [x - sw / 2.0, k], [x - tip / 2.0, end], [x + tip / 2.0, end], [x + sw / 2.0, k], [x + sw / 2.0, top]];
        area_of(soften(&p, tip * 0.4, 0.0))
    };
    let mut area: Multi;
    if o.only {
        let m: Vec<XY> = o.motif.iter().map(|q| [q[0] * o.size, q[1] * o.size]).collect();
        let fig = area_of(if o.tool > 0.0 { soften(&m, 0.0, o.tool / 2.0) } else { m });
        let b = span(&fig);
        // bis zur Mitte der Figur hinauf, damit der Stab sicher im Vollen endet
        let on = |x: f64| union(fig.clone(), &[rod(x, (b[1] * 0.1).max(b[1] + sw), b[1])]);
        area = on(0.0)?;
        if area.len() > 1 {
            // in der Mitte ist nichts (Musiknote): der Stab steht unter der tiefsten Stelle
            let low = fig.iter().flatten().flatten().fold([0.0, f64::MAX], |m, q| if q[1] < m[1] { *q } else { m });
            area = on(low[0])?;
        }
    } else {
        let (a, b) = (wide / 2.0 + o.margin, high / 2.0 + o.margin);
        let body = area_of(outline(&o.shape, a, b, o.radius));
        let s = span(&body);
        // Unterkante des Schilds an der Stelle des Stabs
        let low = |x: f64| body.iter().flatten().flat_map(|r| r.windows(2)).filter(|w| (w[0][0] - x) * (w[1][0] - x) <= 0.0 && w[0][0] != w[1][0]).map(|w| w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / (w[1][0] - w[0][0])).fold(0.0, f64::min);
        let spots: Vec<f64> = if o.two { vec![-a * 0.6, a * 0.6] } else { vec![0.0] };
        let rods: Vec<Multi> = spots.iter().map(|x| rod(*x, low(*x) * 0.5, low(*x))).collect();
        let whole = union(body.clone(), &rods)?;
        // Hohlkehle am Übergang: dort bricht ein Stab sonst zuerst
        let ring = whole.first().and_then(|p| p.first()).cloned().unwrap_or_default();
        area = area_of(soften(&ring, 0.0, (sw * 0.35).max(o.tool / 2.0 + 0.1)));
        if o.motif.len() > 2 {
            let m: Vec<XY> = o.motif.iter().map(|q| [q[0] * o.size, q[1] * o.size]).collect();
            let q = span(&area_of(m.clone()));
            // ein Viertel steckt hinter dem Schild, aber nie in der Schrift
            let deep = ((q[3] - q[1]) * 0.25).min(o.margin * 0.9 + (s[3] - b));
            let m: Vec<XY> = m.iter().map(|p| [p[0], p[1] - q[1] + s[3] - deep]).collect();
            area = union(area, &[area_of(if o.tool > 0.0 { soften(&m, 0.0, o.tool / 2.0) } else { m })])?;
        }
        if !text.is_empty() {
            let t = span(text);
            let put = moved(text, [-(t[0] + t[2]) / 2.0, -(t[1] + t[3]) / 2.0]);
            if o.open {
                area = cut(area, &[put])?;
                (area, _, out.loose) = hold(area, o.link, true, high.max(1.0))?;
            } else {
                out.marks = put;
            }
        }
    }
    if out.loose == 0 {
        out.loose = area.len().saturating_sub(1);
    }
    out.thin = thinnest(&area);
    let s = span(&area);
    out.size = [s[2] - s[0], s[3] - s[1]];
    out.area = area;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, rect};

    fn defaults() -> Opts {
        Opts { shape: "plate".into(), margin: 6.0, radius: 5.0, spike: 90.0, sw: 9.0, two: false, motif: vec![], size: 35.0, only: false, open: false, link: 2.0, tool: 0.0 }
    }
    #[test]
    fn every_stake_is_one_piece() {
        // eine O-förmige Fläche als Schrift: die Mitte hängt an Stegen
        let o_ring = cut(area_of(circle([0.0, 0.0], 8.0)), &[area_of(circle([0.0, 0.0], 5.0))]).unwrap();
        for shape in SHAPES {
            for two in [false, true] {
                for open in [false, true] {
                    for motif in [vec![], circle([0.0, 0.0], 0.5)] {
                        for tool in [0.0, 2.0] {
                            let s = stake(&Opts { shape: shape.into(), two, open, tool, motif: motif.clone(), ..defaults() }, &o_ring, 60.0, 16.0).unwrap();
                            let name = format!("{shape} {two} {open} {} {tool}", motif.len());
                            assert_eq!((s.area.len(), s.loose), (1, 0), "{name}");
                            // die Spitze ist mit Absicht dünn, sonst nichts
                            let low = span(&s.area)[1] + 40.0;
                            let th = s.thin.unwrap();
                            assert!(th.0 > 1.95 || th.1[1] < low, "{name}: {th:?}");
                            assert!(s.marks.iter().flatten().flatten().all(|q| crate::kit::inside(&s.area, q[0], q[1])), "{name}");
                        }
                    }
                }
            }
        }
    }
    /// von Hand: Schild 60 + 2 · 6 breit, 16 + 2 · 6 hoch, Stab 90 lang
    #[test]
    fn sizes_by_hand() {
        let s = stake(&defaults(), &rect(0.0, 0.0, 60.0, 16.0), 60.0, 16.0).unwrap();
        assert!((s.size[0] - 72.0).abs() < 0.02 && (s.size[1] - 118.0).abs() < 0.3, "{:?}", s.size);
        // nur die Figur: Kreis 35 und Stab 90
        // jedes Motiv hält am Stab, auch die Musiknote, die in der Mitte offen ist
        for (id, l, _) in crate::boxpattern::THEMES.iter() {
            for m in l.iter().filter_map(|s| crate::boxpattern::tile(s)) {
                for tool in [0.0, 2.0] {
                    let s = stake(&Opts { only: true, tool, size: 70.0, motif: m.clone(), ..defaults() }, &vec![], 0.0, 0.0).unwrap();
                    assert_eq!((s.area.len(), s.loose), (1, 0), "{id}");
                }
            }
        }
        let s = stake(&Opts { only: true, motif: circle([0.0, 0.0], 0.5), ..defaults() }, &vec![], 0.0, 0.0).unwrap();
        assert!((s.size[1] - 125.0).abs() < 0.3 && s.area.len() == 1, "{:?}", s.size);
    }
}
