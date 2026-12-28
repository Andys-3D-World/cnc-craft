//! LAMELLEN-LAMPE: senkrechte Lamellen stehen wie Strahlen um zwei runde Scheiben. Jede Lamelle hat innen zwei Schlitze, jede Scheibe
//! außen Kerben: Von außen hineingeschoben sitzen beide halb ineinander. Welt: die Achse ist z, unten ist z = 0.
use crate::flatkit::{area_of, circle, cut, slot, soften, tidy, turned, XY};
use crate::kit::{plate, Piece, Place};
use crate::polyclip::Multi;
use std::f64::consts::{PI, TAU};

pub const SHAPES: [&str; 5] = ["straight", "belly", "waist", "cone", "wave"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    /// hängt an der Decke: Fassung in der oberen Scheibe, unten offen
    pub hang: bool,
    /// Zahl der Lamellen, ihre Tiefe von innen nach außen
    pub n: usize,
    pub dep: f64,
    /// Durchmesser an der dicksten Stelle, Höhe
    pub w: f64,
    pub h: f64,
    /// so hoch liegt die Scheibe mit der Fassung über dem Tisch (hängend: unter dem oberen Ende)
    pub foot: f64,
    /// Loch für die Fassung, 0 = keins
    pub hole: f64,
    pub vents: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Lamp {
    pub pieces: Vec<Piece>,
    /// Weite im Innern an der engsten Stelle
    pub inner: f64,
    /// Lücke zwischen zwei Lamellen innen
    pub gap: f64,
    pub hole_fits: bool,
    /// größtes Loch, das hineinpasst
    pub most_hole: f64,
}

/// Mitte der Lamelle in der Höhe z (0 … 1), als Anteil am größten Wert
fn mid(shape: &str, z: f64) -> f64 {
    match shape {
        "belly" => 0.72 + 0.28 * (PI * z).sin(),
        "waist" => 1.0 - 0.28 * (PI * z).sin(),
        "cone" => 1.0 - 0.4 * z,
        "wave" => 0.88 + 0.12 * (TAU * 1.25 * z).cos(),
        _ => 1.0,
    }
}
/// Steg zwischen zwei Kerben einer Scheibe
pub fn web(t: f64) -> f64 {
    (1.2 * t).max(4.0)
}
/// Höhen der beiden Scheiben, Unterseite: [Fassung, Ring]
fn heights(o: &Opts) -> [f64; 2] {
    let end = (2.5 * o.t).max(12.0);
    let foot = o.foot.max(end);
    if o.hang { [o.h - foot - o.t, end] } else { [foot, o.h - end - o.t] }
}
/// so tief greifen Lamelle und Scheibe ineinander, jeder die Hälfte davon
fn grip(o: &Opts) -> f64 {
    o.dep / 3.0
}
/// größte Zahl an Lamellen, bei der die Scheiben zwischen den Kerben noch halten
pub fn most(o: &Opts) -> usize {
    let r = (o.w - o.dep) / 2.0;
    let m = heights(o).map(|z| r * mid(&o.shape, (z + o.t / 2.0) / o.h) - grip(o) / 2.0);
    (TAU * m[0].min(m[1]) / (o.t + o.play + web(o.t))).floor().max(0.0) as usize
}

pub fn lamp(o: &Opts) -> Result<Lamp, String> {
    let (n, t, tool, h) = (o.n, o.t, o.tool, o.h);
    let g = grip(o);
    // Mitte der Lamelle an der dicksten Stelle
    let r = (o.w - o.dep) / 2.0;
    let zs = heights(o);
    if n < 5 || g < 4.0 || r < o.dep || (zs[0] - zs[1]).abs() < 3.0 * t + 10.0 {
        return Err("small".into());
    }
    if n > most(o) {
        return Err("many".into());
    }
    let c = |z: f64| r * mid(&o.shape, z / h);
    let k = 96;
    let line = |d: f64| (0..=k).map(move |i| h * i as f64 / k as f64).map(move |z| [c(z) + d, z]);
    let ring: Vec<XY> = line(o.dep / 2.0).chain(line(-o.dep / 2.0).collect::<Vec<_>>().into_iter().rev()).collect();
    // Ecken rund, die Kurve bleibt, wie sie ist
    let body = area_of(tidy(if o.shape == "straight" { soften(&[[r - o.dep / 2.0, 0.0], [r + o.dep / 2.0, 0.0], [r + o.dep / 2.0, h], [r - o.dep / 2.0, h]], 3.0, 0.0) } else { ring }));
    let p = o.play / 2.0;
    let mut out = Lamp { hole_fits: true, ..Default::default() };
    let mut cuts: Vec<Multi> = vec![];
    let mut discs: Vec<Piece> = vec![];
    let step = TAU / n as f64;
    out.gap = f64::MAX;
    for (i, z) in zs.iter().enumerate() {
        // Mitte der Lamelle in Höhe der Scheibe; die Kerbe reicht von m bis zum Rand, der Schlitz von innen bis m
        let c0 = c(z + t / 2.0);
        let (m, rd) = (c0, c0 + g / 2.0);
        let m = m - g / 2.0;
        cuts.push(area_of(slot(c0 - 2.0 * o.dep, z - p, m + p, z + t + p, tool, [false, true, true, false])));
        let notch = |j: usize| area_of(turned(slot(m - p, -t / 2.0 - p, rd + 10.0, t / 2.0 + p, tool, [true, false, false, true]), j as f64 * step, [0.0; 2]));
        let mut holes: Vec<Multi> = (0..n).map(notch).collect();
        let bones = if tool > 0.0 { tool / 2.0 } else { 0.0 };
        let free = m - p - bones - (2.5 * t).max(10.0);
        if i == 0 {
            let rh = if o.hole > 0.0 { (o.hole / 2.0).max(tool / 2.0) } else { 0.0 };
            let rim = (2.0 * t).max(8.0);
            out.most_hole = (2.0 * (free - rim / 2.0)).max(0.0);
            out.hole_fits = 2.0 * rh <= out.most_hole;
            if rh > 0.0 && out.hole_fits {
                holes.push(area_of(circle([0.0; 2], rh)));
            }
            // Luftlöcher um die Fassung
            let (lo, hi) = (rh + rim * 0.7, free);
            let d = (hi - lo).min(12.0);
            if o.vents && out.hole_fits && d >= tool.max(5.0) {
                let q = (lo + hi) / 2.0;
                let k = ((TAU * q / (2.0 * d)) as usize).clamp(3, 24);
                holes.extend((0..k).map(|i| TAU * i as f64 / k as f64).map(|a| area_of(circle([q * a.cos(), q * a.sin()], d / 2.0))));
            }
        } else if free > 8.0 {
            holes.push(area_of(circle([0.0; 2], free)));
        }
        out.gap = out.gap.min(TAU * (c0 - o.dep / 2.0) / n as f64 - t);
        let disc = plate(area_of(circle([0.0; 2], rd)), &holes)?;
        discs.push(Piece::new(["lampHolder", "lampRing"][i], disc, vec![Place::flat([0.0, 0.0, *z])]));
    }
    let slat = cut(body, &cuts)?;
    let at = (0..n)
        .map(|j| (j as f64 * step).sin_cos())
        // die Platte liegt mittig auf ihrem Strahl
        .map(|(s, c)| Place { o: [-s * t / 2.0, c * t / 2.0, 0.0], u: [c, s, 0.0], v: [0.0, 0.0, 1.0] })
        .collect();
    out.pieces.push(Piece::new("lampSlat", slat, at));
    out.pieces.extend(discs);
    out.inner = 2.0 * (0..=k).map(|i| c(h * i as f64 / k as f64) - o.dep / 2.0).fold(f64::MAX, f64::min);
    Ok(out)
}

#[cfg(test)]
pub(crate) fn defaults(shape: &str) -> Opts {
    Opts { shape: shape.into(), hang: false, n: 24, dep: 24.0, w: 170.0, h: 240.0, foot: 30.0, hole: 40.0, vents: true, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    #[test]
    fn every_slat_lamp_goes_together() {
        for shape in SHAPES {
            for (hang, n, dep, w, h, t, tool) in [(false, 24, 24.0, 170.0, 240.0, 4.0, 0.0), (true, 16, 30.0, 220.0, 180.0, 3.0, 0.0), (false, 12, 36.0, 260.0, 400.0, 6.0, 3.0), (true, 99, 18.0, 200.0, 220.0, 3.0, 0.0)] {
                let mut o = Opts { hang, n, dep, w, h, t, tool, ..defaults(shape) };
                // so viele, wie gerade noch gehen
                o.n = o.n.min(most(&o));
                let l = lamp(&o).unwrap();
                let name = format!("{shape} {hang} {} {t}", o.n);
                assert!(l.hole_fits && l.gap > 1.0, "{name} {}", l.gap);
                assert_eq!(l.pieces.iter().map(|p| p.at.len()).sum::<usize>(), o.n + 2);
                assert_eq!(clash(&l.pieces, t, 0.03), None, "{name}");
                for p in &l.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 3.4, "{name} {}: {th:?}", p.name);
                }
                // nichts steht über den Durchmesser hinaus, die Scheiben greifen in die Lamellen
                let b = span(&l.pieces[0].area);
                assert!((b[2] - w / 2.0).abs() < 0.2 && (b[3] - b[1] - h).abs() < 1e-6, "{name}: {b:?}");
                o.n = most(&o) + 1;
                assert_eq!(lamp(&o).unwrap_err(), "many", "{name}");
            }
        }
        assert_eq!(lamp(&Opts { w: 60.0, ..defaults("belly") }).unwrap_err(), "small");
        assert!(!lamp(&Opts { hole: 110.0, ..defaults("straight") }).unwrap().hole_fits);
    }
    /// von Hand: Ø 170 mit 24 tiefen Lamellen, ihre Mitte liegt bei 73. Scheibe bis 73 + 4 = 77, Kerbe 8 tief ab 69; innen bleiben 122
    #[test]
    fn a_lamp_by_hand() {
        let l = lamp(&Opts { play: 0.0, ..defaults("straight") }).unwrap();
        assert!((l.inner - 122.0).abs() < 1e-9, "{}", l.inner);
        let b = span(&l.pieces[1].area);
        assert!((b[1] + 77.0).abs() < 0.35, "{b:?}");
        assert!(crate::kit::inside(&l.pieces[1].area, 68.5, 0.0) && !crate::kit::inside(&l.pieces[1].area, 69.5, 0.0));
        // Umfang bei 69: 433,5, je Lamelle 4 + 4,8 Steg
        assert_eq!(most(&Opts { play: 0.0, ..defaults("straight") }), 49);
    }
}
