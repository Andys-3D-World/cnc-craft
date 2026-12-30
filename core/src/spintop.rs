//! KREISEL: eine Scheibe mit graviertem Muster, das sich beim Drehen verändert. Der Stiel ist ein Rundstab mit zwei kleinen Ringen
//! oder besteht aus zwei gekreuzten Platten. Alle Muster sind so gebaut, dass der Schwerpunkt praktisch in der Mitte bleibt.
//! Welt: z nach oben, die Kreisel stehen auf der Spitze nebeneinander.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, cut, filleted, slot, steps, union, XY};
use crate::kit::{plate, Piece, Place};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const PATTERNS: [&str; 7] = ["spiral", "arcs", "check", "cone", "swirl", "star", "dots"];
/// Scheiben, deren Schwerpunkt in der Mitte liegt („round“ = rund, dazu Umrisse aus contours.rs)
pub const FORMS: [&str; ALL.len() + 1] = join(&["round"], &[]);
/// rundum gleich gebaut: das Muster bleibt im größten Kreis darin
const EVEN: [&str; 6] = ["flower", "clover", "star", "sun", "hexagon", "octagon"];
pub const STEMS: [&str; 2] = ["rod", "cross"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Muster des ersten Kreisels, „none“ = ohne; die weiteren bekommen die nächsten Muster
    pub pattern: String,
    pub n: usize,
    pub d: f64,
    /// Rand in Wellen statt rund
    pub wave: bool,
    pub form: String,
    pub stem: String,
    /// Ø des Rundstabs
    pub rod: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Tops {
    pub pieces: Vec<Piece>,
    /// Mitte der Rundstäbe und ihre Länge; sie beginnen auf dem Tisch
    pub rods: Vec<XY>,
    pub rod_len: f64,
    /// Höhe eines Kreisels, Höhe der Scheibe über dem Tisch
    pub high: f64,
    pub low: f64,
}

/// Feld zwischen zwei Radien, `wide` (Bogenmaß) breit; es dreht sich von innen nach außen um `turn` weiter
fn band(r0: f64, r1: f64, from: f64, wide: f64, turn: f64) -> Multi {
    let k = ((steps(r1) as f64 * turn.abs() / (2.0 * PI)).ceil() as usize).max(1);
    let e = ((steps(r1) as f64 * wide / (2.0 * PI)).ceil() as usize).max(2);
    let p = |s: f64, a: f64| { let r = r0 + (r1 - r0) * s; [r * a.cos(), r * a.sin()] };
    let mut out: Vec<XY> = (0..=k).map(|i| i as f64 / k as f64).map(|s| p(s, from + turn * s)).collect();
    out.extend((1..e).map(|i| p(1.0, from + turn + wide * i as f64 / e as f64)));
    out.extend((0..=k).rev().map(|i| i as f64 / k as f64).map(|s| p(s, from + turn * s + wide)));
    out.extend((1..e).rev().map(|i| p(0.0, from + wide * i as f64 / e as f64)));
    area_of(out)
}
/// Muster zwischen den Radien `r0` und `r1`, Mitte (0, 0)
pub fn pattern(id: &str, r0: f64, r1: f64) -> Result<Multi, String> {
    let s = r1 - r0;
    let ring = |r: f64, k: usize, wide: f64, from: f64, h: f64| (0..k).flat_map(move |i| band(r, r + h, from + 2.0 * PI * i as f64 / k as f64, wide, 0.0)).collect::<Multi>();
    Ok(match id {
        // zwei Arme, gegenüber: scheint zu wachsen oder zu schrumpfen
        "spiral" => (0..2).flat_map(|i| band(r0, r1, PI * i as f64, PI / 2.0, 4.0 * PI)).collect(),
        "swirl" => (0..7).flat_map(|i| band(r0, r1, 2.0 * PI * i as f64 / 7.0, PI / 7.0, 0.9)).collect(),
        // zwei dunkle Viertel, dazwischen kurze Bögen in drei Gruppen: dort sehen viele beim Drehen blasse Farben
        "arcs" => {
            let mut out = ring(r0, 2, PI / 2.0, 0.0, s);
            let p = s / 9.0;
            for k in 0..9 {
                out.extend(ring(r0 + (k as f64 + 0.27) * p, 2, PI / 6.0 - 0.02, PI / 2.0 + (k / 3) as f64 * PI / 6.0 + 0.01, 0.46 * p));
            }
            out
        }
        // Schachbrett aus vier Ringen, nach außen immer höher
        "check" => (0..4).flat_map(|k| ring(r0 + s * [0.0, 0.18, 0.4, 0.67][k], 8, PI / 8.0 - 0.01, PI / 8.0 * (k % 2) as f64, s * [0.17, 0.21, 0.26, 0.33][k])).collect(),
        // Ringe, deren Mitte Schritt für Schritt wandert: beim langsamen Drehen wird daraus ein Kegel
        "cone" => {
            let mut out: Multi = vec![];
            for k in 0..5 {
                let (r, c) = (r1 * (1.0 - 0.16 * k as f64), [0.055 * r1 * k as f64, 0.0]);
                let w = 0.055 * r1;
                out.extend(cut(area_of(circle(c, r)), &[area_of(circle(c, r - w)), area_of(circle([0.0; 2], r0))])?);
            }
            out
        }
        // Sterne ineinander: beim Drehen werden weiche Ringe daraus
        "star" => {
            let star = |k: f64, a: f64| area_of(crate::seasonshapes::star_points(0.0, 0.0, 8, r1 * k, r1 * k * 0.72).into_iter().map(|q| [q[0] * f64::cos(a) - q[1] * f64::sin(a), q[0] * f64::sin(a) + q[1] * f64::cos(a)]).collect());
            let hub = area_of(circle([0.0; 2], r0));
            let mut out = cut(star(1.0, 0.0), &[star(0.82, PI / 8.0)])?;
            out.extend(cut(star(0.66, 0.0), &[star(0.5, PI / 8.0), hub])?);
            out
        }
        // Punkte auf sechs Spiralen: beim Drehen stehen dort Kreise
        "dots" => {
            let m = 4;
            let mut out: Multi = vec![];
            for j in 0..6 {
                for i in 0..m {
                    let f = (i as f64 + 0.5) / m as f64;
                    let (a, r) = (2.0 * PI * (j as f64 / 6.0 + 0.3 * f), r0 + s * f);
                    out.extend(area_of(circle([r * a.cos(), r * a.sin()], s / m as f64 * (0.3 + 0.18 * f))));
                }
            }
            out
        }
        _ => vec![],
    })
}

/// Schwerpunkt der Fläche
fn heavy(r: &[XY]) -> XY {
    let (mut s, mut a) = ([0.0; 2], 0.0);
    for i in 0..r.len() {
        let (p, q) = (r[i], r[(i + 1) % r.len()]);
        let c = p[0] * q[1] - q[0] * p[1];
        (s, a) = ([s[0] + (p[0] + q[0]) * c, s[1] + (p[1] + q[1]) * c], a + 3.0 * c);
    }
    [s[0] / a, s[1] / a]
}
/// kleinster Abstand vom Rand zur Mitte
fn near(r: &[XY]) -> f64 {
    (0..r.len()).map(|i| {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let k = (-(a[0] * e[0] + a[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-12)).clamp(0.0, 1.0);
        (a[0] + k * e[0]).hypot(a[1] + k * e[1])
    }).fold(f64::MAX, f64::min)
}
pub fn tops(o: &Opts) -> Result<Tops, String> {
    let (t, d, p) = (o.t, o.d, o.play);
    let rod = o.stem != "cross";
    // --- Stiel: so breit ist die Mitte, in der kein Muster steht
    let neck = t + 2.0 * (0.8 * t).max(2.6);
    let hub = if rod { o.rod / 2.0 + (1.1 * t).max(4.5) } else { neck / 2.0 };
    // Blume, Stern und Co.: das Muster bleibt in dem Kreis, der in die Form passt
    let form = (o.form != "round").then(|| crate::contours::contour(&o.form, d)).flatten().map(|r| {
        // der Stiel steht im Schwerpunkt, sonst eiert der Kreisel
        let r = crate::flatkit::soften(&r, 0.0, o.tool / 2.0);
        let c = heavy(&r);
        r.into_iter().map(|q| [q[0] - c[0], q[1] - c[1]]).collect::<Vec<XY>>()
    });
    let round = form.as_ref().map_or(d / 2.0, |r| near(r));
    let edge = if o.wave && form.is_none() { 0.075 * d } else { (0.045 * d).max(2.0) };
    // Herz, Katze und Co. sind nicht rundum gleich: dort füllt das Muster die ganze Form
    let far = form.iter().flatten().map(|q| q[0].hypot(q[1])).fold(0.0, f64::max);
    let filled = form.is_some() && !EVEN.contains(&o.form.as_str());
    let (r0, r1) = (hub + if rod { 1.5 } else { 3.0 }, if filled { far } else { round - edge });
    if r1 - r0 < 8.0 || (filled && round < r0 + edge) || !(t > 0.0) {
        return Err("small".into());
    }
    // ragt eine Form weit hinaus, braucht sie unten mehr Platz zum Kippen
    let low = (0.24 * d).max(if far > 0.53 * d { 0.48 * far } else { 0.0 }).max(t + 8.0);
    let grip = 26.0;
    let mut out = Tops { low, ..Default::default() };
    let n = o.n.max(1);
    let x = |i: usize| (i as f64 - (n - 1) as f64 / 2.0) * (d + 10.0);
    let body = if let Some(r) = form {
        area_of(r)
    } else if o.wave {
        let k = steps(d / 2.0).max(180);
        area_of((0..k).map(|i| 2.0 * PI * i as f64 / k as f64).map(|a| { let r = d / 2.0 * (0.95 + 0.05 * (12.0 * a).cos()); [r * a.cos(), r * a.sin()] }).collect())
    } else {
        area_of(circle([0.0; 2], d / 2.0))
    };
    let hole = if rod {
        area_of(circle([0.0; 2], (o.rod + p) / 2.0))
    } else {
        let (a, b) = ((neck + p) / 2.0, (t + p) / 2.0);
        union(area_of(slot(-a, -b, a, b, o.tool, [true; 4])), &[area_of(slot(-b, -a, b, a, o.tool, [true; 4]))])?
    };
    let inset = if filled { Some(crate::flatkit::shifted(&body, -edge)?) } else { None };
    let body = plate(body, &[hole])?;
    let first = PATTERNS.iter().position(|q| *q == o.pattern);
    for i in 0..n {
        let mut marks = first.map(|f| pattern(PATTERNS[(f + i) % PATTERNS.len()], r0, r1)).transpose()?.unwrap_or_default();
        if let Some(q) = &inset {
            marks = crate::flatkit::common(marks, q.clone())?;
        }
        out.pieces.push(Piece { marks, ..Piece::new("sptDisc", body.clone(), vec![Place::flat([x(i), 0.0, low])]) });
    }
    if rod {
        let ring = plate(area_of(circle([0.0; 2], hub)), &[area_of(circle([0.0; 2], (o.rod + p) / 2.0))])?;
        out.pieces.push(Piece::new("sptRing", ring, (0..n).flat_map(|i| [low - t, low + t].map(|z| Place::flat([x(i), 0.0, z]))).collect()));
        out.high = low + 2.0 * t + grip;
        out.rods = (0..n).map(|i| [x(i), 0.0]).collect();
        out.rod_len = out.high;
        return Ok(out);
    }
    // --- zwei Platten über Kreuz; die eine trägt die Spitze, die andere beginnt etwas darüber
    let high = low + t + grip;
    out.high = high;
    let (sh, side) = (neck / 2.0 + t.max(4.0), 0.55 * low);
    let end = 0.5 * neck - 0.4;
    let upper = [([sh, side], 2.0), ([sh, low], 0.0), ([neck / 2.0, low], 0.0), ([neck / 2.0, low + t], 0.0), ([end, high], 0.5 * end)];
    let both = |foot: &[(XY, f64)]| {
        let mut q: Vec<(XY, f64)> = foot.to_vec();
        q.extend(upper);
        q.extend(upper.iter().rev().map(|(v, r)| ([-v[0], v[1]], *r)));
        q.extend(foot.iter().rev().filter(|(v, _)| v[0] > 0.0).map(|(v, r)| ([-v[0], v[1]], *r)));
        area_of(filleted(&q))
    };
    // Höhe, in der die Flanke breit genug für den Schlitz und Holz daneben ist
    let w = (t + p) / 2.0 + 2.6_f64.max(0.6 * t);
    let yb = side * w / sh;
    let mid = (low + t + high) / 2.0 - 0.35 * grip;
    let half = (t + p) / 2.0;
    let a = plate(both(&[([0.0, 0.0], 1.6)]), &[area_of(slot(-half, mid - p / 2.0, half, high + 5.0, o.tool, [true, true, false, false]))])?;
    let b = plate(both(&[([w, yb], 0.0)]), &[area_of(slot(-half, -5.0, half, mid + p / 2.0, o.tool, [false, false, true, true]))])?;
    if a.len() != 1 || b.len() != 1 {
        return Err("small".into());
    }
    out.pieces.push(Piece::new("sptStem", a, (0..n).map(|i| Place::front([x(i), t / 2.0, 0.0])).collect()));
    out.pieces.push(Piece::new("sptCross", b, (0..n).map(|i| Place::side([x(i) - t / 2.0, 0.0, 0.0])).collect()));
    Ok(out)
}

pub fn preset() -> Opts {
    Opts { pattern: "spiral".into(), n: 3, d: 64.0, wave: false, form: "round".into(), stem: "rod".into(), rod: 6.0, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, sheet, thinnest};
    use crate::kit::clash;

    /// Schwerpunkt einer Fläche mal Inhalt
    fn moment(m: &Multi) -> XY {
        let mut out = [0.0; 2];
        for r in m.iter().flatten() {
            for i in 0..r.len() {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                let c = a[0] * b[1] - b[0] * a[1];
                out = [out[0] + (a[0] + b[0]) * c / 6.0, out[1] + (a[1] + b[1]) * c / 6.0];
            }
        }
        out
    }
    #[test]
    fn every_top_goes_together_and_is_balanced() {
        for stem in STEMS {
            for (d, t, tool, wave) in [(64.0, 4.0, 0.0, false), (50.0, 3.0, 1.0, true), (90.0, 6.0, 3.0, false), (120.0, 9.0, 6.0, true), (150.0, 3.0, 2.0, false)] {
                let o = Opts { d, t, tool, wave, stem: stem.into(), n: 7, ..preset() };
                let name = format!("{stem} {d} {t} {tool}");
                let s = tops(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                for q in &s.pieces {
                    assert_eq!(q.area.len(), 1, "{name} {}", q.name);
                    let th = thinnest(&q.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 1.6, "{name} {}: {th:?}", q.name);
                }
                for (k, q) in s.pieces[..7].iter().enumerate() {
                    // eine Gravur von 0,5 mm verschiebt den Schwerpunkt um höchstens 0,3 % des Durchmessers
                    let m = moment(&q.marks);
                    let off = m[0].hypot(m[1]) * 0.5 / (material(&q.area) * t);
                    assert!(off < 0.003 * d, "{name} {}: {off}", PATTERNS[k]);
                    assert!(q.marks.iter().flatten().flatten().all(|v| v[0].hypot(v[1]) < d / 2.0 - 1.9), "{name} {}", PATTERNS[k]);
                    let part = material(&q.marks) / (PI * d * d / 4.0);
                    assert!((0.04..0.6).contains(&part), "{name} {}: {part}", PATTERNS[k]);
                }
            }
        }
        assert!(tops(&Opts { d: 30.0, ..preset() }).is_err());
        assert!(tops(&Opts { pattern: "none".into(), ..preset() }).unwrap().pieces.iter().all(|p| p.marks.is_empty()));
    }
    /// bei jeder Form liegt der Schwerpunkt in der Mitte des Stiels
    #[test]
    fn every_form_is_balanced() {
        for form in &FORMS[1..] {
            for (stem, d, t, tool) in [("rod", 70.0, 4.0, 0.0), ("rod", 100.0, 6.0, 3.0), ("cross", 90.0, 4.0, 2.0)] {
                let o = Opts { form: form.to_string(), d, t, tool, stem: stem.into(), n: 7, ..preset() };
                let s = tops(&o).unwrap_or_else(|e| panic!("{form} {stem} {d}: {e}"));
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{form} {stem}");
                for q in &s.pieces[..7] {
                    let (m, w) = (moment(&q.area), material(&q.area));
                    assert!(m[0].hypot(m[1]) / w < 0.002 * d, "{form} {stem} {d}: {:?}", [m[0] / w, m[1] / w]);
                    assert!(thinnest(&q.area).map_or(9.0, |t| t.0) > 1.6, "{form} {stem} {d}");
                    // das Muster hält Abstand vom Rand
                    assert!(!q.marks.is_empty() && q.marks.iter().flatten().flatten().all(|v| crate::motifs::gap(&q.area[0][0], *v) > 1.9), "{form} {stem} {d}");
                }
            }
        }
        // zu klein für ein Muster
        assert!(tops(&Opts { form: "star".into(), d: 40.0, ..preset() }).is_err());
    }
    /// von Hand: die Scheibe liegt bei 0,24 · 64 = 15,36; darüber Ring und Griff: 15,36 + 8 + 26 = 49,36
    #[test]
    fn sizes_by_hand() {
        let s = tops(&preset()).unwrap();
        assert!((s.low - 15.36).abs() < 1e-9 && (s.rod_len - 49.36).abs() < 1e-9);
        assert_eq!((s.rods.len(), s.pieces.len(), s.pieces[3].at.len()), (3, 4, 6));
        // ein Viertel eines Rings von 10 bis 20: π · (400 − 100) / 4 = 235,6
        assert!((material(&band(10.0, 20.0, 0.3, PI / 2.0, 0.0)) - 235.62).abs() < 0.3);
        assert!((material(&band(10.0, 20.0, 0.3, PI / 2.0, 6.0)) - 235.62).abs() < 0.6);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut l: Vec<_> = tops(&Opts { n: 7, ..preset() }).unwrap().pieces;
        l.extend(tops(&Opts { stem: "cross".into(), wave: true, tool: 1.0, ..preset() }).unwrap().pieces);
        sheet("look.svg", &l.into_iter().map(|p| (p.area, p.marks)).collect::<Vec<_>>());
    }
}
