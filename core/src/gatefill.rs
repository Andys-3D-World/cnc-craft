//! ZAUN- UND TORFÜLLUNG: ein Rahmen mit Stäben, Wellen, Schuppen, Ringen, Strahlen oder Schilf, alles aus einem Stück Blech.
//! Muster selbst gerechnet. Der obere Rand ist gerade, ein Bogen nach oben oder eine Mulde.
use crate::flatkit::{area_of, circle, closed, cut, material, ribbon, XY};
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, polygon_area};
use std::f64::consts::PI;

pub const PATTERNS: [&str; 8] = ["bars", "lean", "diamond", "waves", "scales", "rings", "rays", "reed"];
pub const TOPS: [&str; 3] = ["flat", "arch", "dip"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub pattern: String,
    pub top: String,
    pub w: f64,
    /// Höhe an den Seiten; `rise` = Bogen darüber oder Mulde darunter
    pub h: f64,
    pub rise: f64,
    pub rim: f64,
    /// Breite der Stäbe und Lücke dazwischen
    pub bar: f64,
    pub gap: f64,
    /// Neigung der Stäbe aus der Senkrechten (Grad)
    pub angle: f64,
    /// Löcher in den Ecken (0 = keine)
    pub hole: f64,
}
#[derive(Default, Debug)]
pub struct Fill {
    pub area: Multi,
    pub loose: usize,
    pub openings: usize,
    /// wirkliche Lücke zwischen zwei Stäben (nur gerade und schräge Stäbe)
    pub gap: Option<f64>,
    /// Material neben den Eck-Löchern
    pub wall: Option<f64>,
}

fn outer(o: &Opts) -> Vec<XY> {
    let rise = match o.top.as_str() {
        "arch" => o.rise,
        "dip" => -o.rise.min(o.h * 0.6),
        _ => 0.0,
    };
    let mut p = vec![[0.0, 0.0], [o.w, 0.0]];
    if rise == 0.0 {
        p.extend([[o.w, o.h], [0.0, o.h]]);
        return p;
    }
    // Kreisbogen über die ganze Breite
    let a = rise.abs().min(o.w / 2.0);
    let r = (o.w * o.w / 4.0 + a * a) / (2.0 * a);
    let half = ((o.w / 2.0) / r).clamp(-1.0, 1.0).asin();
    let half = if a > r { PI - half } else { half };
    let n = 96;
    p.extend((0..=n).map(|i| half - 2.0 * half * i as f64 / n as f64).map(|t| [o.w / 2.0 + r * t.sin(), o.h + rise.signum() * (r * t.cos() - (r - a))]));
    p
}

/// Fester Zufall: gleiche Eingaben, gleiches Schilf
fn chance(i: usize, k: usize) -> f64 {
    let v = ((i as f64 * 12.9898 + k as f64 * 78.233).sin() * 43758.5453).abs();
    v - v.floor()
}
fn arc(c: XY, r: f64, a0: f64, a1: f64) -> Vec<XY> {
    let n = ((crate::flatkit::steps(r) as f64 * (a1 - a0).abs() / (2.0 * PI)).ceil() as usize).max(4);
    (0..=n).map(|i| a0 + (a1 - a0) * i as f64 / n as f64).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}
/// Halm: unten breit, oben schmal und rund, zur Seite gebogen; mit Kolben wird er zum Rohrkolben
fn blade(x: f64, h: f64, lean: f64, wide: f64, tip: f64, head: bool) -> Vec<Multi> {
    let n = 40;
    let mid = |t: f64| [x + lean * t * t, h * t];
    let half = |t: f64| if head { (wide * 0.3).max(tip / 2.0) } else { (wide / 2.0 * (1.0 - t).powf(0.7)).max(tip / 2.0) };
    let side = |s: f64| (0..=n).map(move |i| i as f64 / n as f64).map(move |t| [mid(t)[0] + s * half(t), mid(t)[1]]);
    let mut out = vec![area_of(side(1.0).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()).collect()), area_of(circle(mid(1.0), half(1.0) * 1.002))];
    if head {
        let l: Vec<XY> = (0..=12).map(|i| mid(0.72 + 0.16 * i as f64 / 12.0)).collect();
        out.push(ribbon(&l, wide * 1.5));
        out.extend([l[0], l[12]].map(|q| area_of(circle(q, wide * 0.7502))));
    }
    out
}

/// Feld ohne die Stäbe. Treffen sich zu viele Kanten fast genau, bricht die Flächen-Rechnung ab: dann rückt jeder Stab für
/// sich um Tausendstel mm
fn field(inner: &[XY], list: &[Multi]) -> Result<Multi, String> {
    let mut last = Err(String::new());
    for k in 0..12 {
        let near = |v: f64| (v * 1e4).round() / 1e4;
        let l: Vec<Multi> = list
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let d = [0, 1].map(|a| (chance(i, 10 + 2 * k + a) - 0.5) * 2e-3 * k as f64);
                m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [near(q[0] + d[0]), near(q[1] + d[1])]).collect()).collect()).collect()
            })
            .collect();
        last = cut(area_of(inner.iter().map(|q| q.map(near)).collect()), &l);
        if last.is_ok() {
            break;
        }
    }
    last
}

pub fn fill(o: &Opts) -> Result<Fill, String> {
    let out = outer(o);
    let inside = |d: f64| offset_polygon(&out, -d, 0.01).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()));
    let Some(inner) = inside(o.rim) else { return Ok(Fill::default()) };
    let high = out.iter().map(|q| q[1]).fold(0.0, f64::max);
    let (free, pitch) = (o.w - 2.0 * o.rim, o.bar + o.gap);
    let mut list: Vec<Multi> = vec![];
    let mut gap = None;
    match o.pattern.as_str() {
        "bars" => {
            let n = ((free - o.gap) / pitch).round().max(0.0);
            let g = (free - n * o.bar) / (n + 1.0);
            gap = Some(g);
            list.extend((0..n as usize).map(|i| o.rim + g + o.bar / 2.0 + i as f64 * (g + o.bar)).map(|x| ribbon(&[[x, 0.0], [x, high]], o.bar)));
        }
        "lean" | "diamond" => {
            let t = o.angle.clamp(-75.0, 75.0).to_radians();
            let step = pitch / t.cos();
            let slope = t.tan() * high;
            let n = ((o.w + slope.abs()) / step).ceil() as i64 + 1;
            gap = Some(o.gap);
            for i in -n..=n {
                let x = o.w / 2.0 + i as f64 * step;
                list.push(ribbon(&[[x - slope / 2.0, 0.0], [x + slope / 2.0, high]], o.bar));
                if o.pattern == "diamond" && slope != 0.0 {
                    list.push(ribbon(&[[x + slope / 2.0, 0.0], [x - slope / 2.0, high]], o.bar));
                }
            }
        }
        "waves" => {
            // zwei Nachbarn schwingen gegeneinander und berühren sich: dazwischen bleiben Blätter
            let n = (free / pitch).round().max(1.0);
            let p = free / n;
            let a = (p - o.bar * 0.55) / 2.0;
            // ganze halbe Wellen zwischen oben und unten
            let clear = (high - 2.0 * o.rim).max(1.0);
            let len = 2.0 * clear / (clear / (p * 1.6)).round().max(1.0);
            let m = (high / 4.0).ceil().clamp(24.0, 400.0) as usize;
            for i in 0..=n as usize {
                let (x, s) = (o.rim + i as f64 * p, if i % 2 == 0 { 1.0 } else { -1.0 });
                list.push(ribbon(&(0..=m).map(|k| high * k as f64 / m as f64).map(|y| [x + s * a * (2.0 * PI * (y - o.rim) / len).sin(), y]).collect::<Vec<_>>(), o.bar));
            }
        }
        "scales" => {
            let n = (free / (2.0 * pitch)).round().max(1.0);
            let r = free / n / 2.0;
            for j in 0..=(high / r).ceil() as i64 {
                for i in -1..=n as i64 {
                    let x = o.rim + r + 2.0 * r * i as f64 + if j % 2 == 0 { 0.0 } else { r };
                    // knapp über den Halbkreis hinaus, damit die Enden im Bogen darunter stecken
                    list.push(ribbon(&arc([x, o.rim + r * j as f64], r, -0.03, PI + 0.03), o.bar));
                }
            }
        }
        "rings" => {
            let n = (free / (pitch + o.bar * 0.4)).round().max(1.0);
            let p = free / n;
            let r = (p + o.bar * 0.6) / 2.0;
            for j in 0..=(high / p).ceil() as i64 {
                for i in 0..n as i64 {
                    let c = [o.rim + p * (i as f64 + 0.5), o.rim + p * (j as f64 + 0.5)];
                    if r > o.bar {
                        list.push(cut(area_of(circle(c, r)), &[area_of(circle(c, r - o.bar))])?);
                    }
                }
            }
        }
        "rays" => {
            let c = [o.w / 2.0, 0.0];
            let r0 = (o.w * 0.14 + o.rim).max(pitch);
            let far = (o.w / 2.0).hypot(high);
            let n = (PI * (o.w / 2.0) / pitch).round().max(4.0);
            for i in 1..n as usize {
                let (s, k) = (PI * i as f64 / n).sin_cos();
                list.push(ribbon(&[[c[0] + k * (r0 - o.bar * 0.4), s * (r0 - o.bar * 0.4)], [c[0] + k * far, s * far]], o.bar));
            }
            list.push(ribbon(&arc(c, r0, 0.0, PI), o.bar * 1.3));
            let r1 = r0 + (o.w / 2.0 - r0) * 0.55;
            list.push(ribbon(&arc(c, r1, 0.0, PI), o.bar));
        }
        _ => {
            let n = (free / pitch).round().max(1.0) as usize;
            let up = high - o.rim;
            for i in 0..n {
                let x = o.rim + free * (i as f64 + 0.5 + 0.5 * (chance(i, 1) - 0.5)) / n as f64;
                let head = i % 4 == 2;
                let h = o.rim + up * if head { 0.72 + 0.2 * chance(i, 2) } else { 0.45 + 0.45 * chance(i, 2) };
                let lean = (chance(i, 3) - 0.5) * if head { 1.6 } else { 5.0 } * pitch;
                list.extend(blade(x, h, lean, o.bar * 1.7, o.bar * 0.6, head));
            }
        }
    }
    // Die Öffnungen sind das Feld im Rahmen ohne die Stäbe. Winzige, wo sich Stäbe fast treffen, bleiben zu; Material mitten
    // in einer Öffnung hinge an nichts
    let tiny = (o.bar * o.bar).min(o.gap * o.gap * 0.2);
    let free = field(&inner, &list)?;
    let loose = free.iter().map(|p| p.len() - 1).sum();
    let mut rings = vec![closed(out)];
    rings.extend(free.into_iter().filter_map(|p| p.into_iter().next()).filter(|r| polygon_area(r).abs() >= tiny));
    let openings = rings.len() - 1;
    // Löcher in den Ecken, mitten im Rahmen
    let mut wall = None;
    if o.hole > 0.0 {
        let d = o.rim / 2.0;
        // unter einem Bogen oder einer Mulde ist die Ecke oben schräg: tiefer setzen
        let top = o.h - if o.top == "dip" { d + o.rim } else { d };
        let spots = [[d, d], [o.w - d, d], [d, top], [o.w - d, top]];
        rings.extend(spots.map(|c| closed(circle(c, o.hole / 2.0))));
        wall = Some(d - o.hole / 2.0);
    }
    Ok(Fill { area: vec![rings], loose, openings, gap, wall })
}
/// Gewicht in kg bei `t` mm Dicke: Stahl, Aluminium
pub fn weight(m: &Multi, t: f64) -> [f64; 2] {
    [7.85e-6, 2.7e-6].map(|k| material(m) * t * k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};

    fn opts(p: &str) -> Opts {
        Opts { pattern: p.into(), top: "flat".into(), w: 900.0, h: 700.0, rise: 120.0, rim: 40.0, bar: 14.0, gap: 60.0, angle: 30.0, hole: 9.0 }
    }

    #[test]
    fn every_pattern_is_one_piece() {
        for p in PATTERNS {
            for top in TOPS {
                let o = Opts { top: top.into(), ..opts(p) };
                let f = fill(&o).unwrap();
                assert_eq!((f.loose, f.area.len()), (0, 1), "{p} {top}");
                let b = span(&f.area);
                assert!((b[2] - b[0] - 900.0).abs() < 1e-6 && (b[3] - if top == "arch" { 820.0 } else { 700.0 }).abs() < 0.01, "{p} {top} {b:?}");
                assert!(f.openings >= 6, "{p} {top}: {}", f.openings);
                // vier Schraubenlöcher sind noch da
                assert_eq!(f.area[0].iter().filter(|r| (polygon_area(r).abs() - PI * 20.25).abs() < 1.0).count(), 4, "{p} {top}");
            }
        }
    }

    /// viele Maße durcheinander: es gibt immer ein Ergebnis aus einem Stück
    #[test]
    fn odd_sizes_work_too() {
        for (i, p) in PATTERNS.iter().cycle().take(64).enumerate() {
            let c = |k: usize, a: f64, b: f64| (a + (b - a) * chance(i, k)).round();
            let top = TOPS[i % 3].into();
            let o = Opts { top, w: c(1, 300.0, 2000.0), h: c(2, 250.0, 1600.0), rise: c(3, 20.0, 300.0), rim: c(4, 15.0, 60.0), bar: c(5, 6.0, 25.0), gap: c(6, 25.0, 120.0), angle: c(7, -60.0, 60.0), hole: 0.0, ..opts(p) };
            let f = fill(&o).unwrap_or_else(|e| panic!("{o:?}: {e}"));
            assert!(f.loose == 0 && f.openings > 0, "{o:?} {} {}", f.loose, f.openings);
        }
    }

    #[test]
    fn straight_bars_share_the_gap_evenly() {
        let f = fill(&opts("bars")).unwrap();
        // 820 mm frei: 10 Stäbe, 11 Lücken
        assert!((f.gap.unwrap() - 680.0 / 11.0).abs() < 1e-9 && f.openings == 11, "{f:?}");
        assert!((thinnest(&f.area).unwrap().0 - 14.0).abs() < 0.01);
        // Rahmen 40 rundherum plus Stäbe 620 hoch, 3 mm Stahl
        let mm2 = 900.0 * 700.0 - 820.0 * 620.0 + 10.0 * 14.0 * 620.0 - 4.0 * PI * 20.25;
        assert!((weight(&f.area, 3.0)[0] - mm2 * 3.0 * 7.85e-6).abs() < 0.01);
    }
}
