//! TISCHKARTEN: `card` = Karte mit Namen, die in einem oder zwei Füßen steht (Schlitz auf Schlitz), auch als Tischnummer;
//! `glass` = Anhänger für den Stiel eines Glases, mit Loch und Schlitz. Die Karte steht mit der Unterkante auf y = 0, Mitte x = 0.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, cut, moved, rect, round_rect, slot, soften, span, thinnest, tidy, union, XY};
use crate::letterstencil::hold;
use crate::motifs::{bounds, gap, panel, put};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const SHAPES: [&str; 5] = ["plate", "ticket", "arch", "house", "cloud"];
/// wo das Motiv sitzt
pub const SPOTS: [&str; 3] = ["top", "left", "none"];

/// Umrisse der Anhänger am Glas: eigene aus boxpattern.rs, dahinter die aus contours.rs
pub const FORMS: [&str; ALL.len()] = join(&["circle", "hex"], &["hexagon", "fish"]);

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    /// Rand um die Schrift, runde Ecken
    pub margin: f64,
    pub radius: f64,
    /// Motiv (Ø 1), Größe und Platz: auf der oberen Kante oder links neben der Schrift
    pub motif: Vec<XY>,
    pub size: f64,
    pub spot: String,
    /// Schrift durchgeschnitten statt graviert, Breite der Stege
    pub open: bool,
    pub link: f64,
    /// ein oder zwei Füße: Länge und Höhe
    pub feet: usize,
    pub fl: f64,
    pub fh: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Card {
    pub area: Multi,
    pub marks: Multi,
    /// Mitte der Schlitze für die Füße
    pub feet: Vec<f64>,
    pub loose: usize,
    pub thin: Option<(f64, XY)>,
    pub size: XY,
}

/// Umriss: Schriftfeld von x −a bis a, y 0 bis h (Rand schon dabei); unten immer gerade
fn outline(shape: &str, a: f64, h: f64, r: f64) -> Vec<XY> {
    match shape {
        "ticket" => {
            // runde Ausschnitte in den Ecken
            let r = r.max(1.0).min(0.3 * h).min(0.4 * a);
            let bite = |c: XY, w0: f64| (0..=16).map(move |i| w0 - PI / 2.0 * i as f64 / 16.0).map(move |w| [c[0] + r * w.cos(), c[1] + r * w.sin()]);
            let mut p: Vec<XY> = vec![];
            for (c, w0) in [([-a, 0.0], PI / 2.0), ([a, 0.0], PI), ([a, h], 1.5 * PI), ([-a, h], 2.0 * PI)] {
                p.extend(bite(c, w0));
            }
            p
        }
        // Bogen und Giebel stehen über dem Feld
        "arch" => {
            let k = 0.35 * a.min(1.4 * h);
            [[-a, 0.0], [a, 0.0]].into_iter().chain((0..=60).map(|i| PI * i as f64 / 60.0).map(|w| [a * w.cos(), h + k * w.sin()])).collect()
        }
        "house" => soften(&[[-a, 0.0], [a, 0.0], [a, h], [0.0, h + 0.5 * a.min(1.4 * h)], [-a, h]], 0.6, 0.0),
        "cloud" => {
            // Kreise über der oberen Kante, der größte in der Mitte
            let mut m = area_of(round_rect(-a, 0.0, a, h, (0.45 * h).min(a)));
            let w = 0.45 * a.min(1.8 * h);
            let list = [([0.0, h - 0.25 * w], w), ([-0.75 * w, h - 0.4 * w], 0.75 * w), ([0.8 * w, h - 0.45 * w], 0.7 * w)].map(|(c, r)| area_of(circle(c, r)));
            m = union(m, &list).unwrap_or_default();
            let ring = m.first().and_then(|p| p.first()).cloned().unwrap_or_default();
            tidy(soften(&ring, 0.4, 0.8))
        }
        _ => round_rect(-a, 0.0, a, h, r.min(h * 0.48)),
    }
}
/// Schriftfeld: so weit bleibt unten frei, damit die Schlitze die Schrift nicht treffen
fn under(o: &Opts) -> f64 {
    o.margin.max(o.fh / 2.0 + (0.4 * o.margin).max(1.5))
}

/// `text` = Fläche der Schrift in ihrer Größe, `wide` × `high` = Feld, für alle Karten gleich
pub fn card(o: &Opts, text: &Multi, wide: f64, high: f64) -> Result<Card, String> {
    let left = o.spot == "left" && o.motif.len() > 2;
    let (side, gapx) = if left { (o.size, (0.5 * o.margin).max(2.0)) } else { (0.0, 0.0) };
    let y0 = under(o);
    // mindestens so breit, dass die Füße Platz haben
    let a = ((wide + side + gapx) / 2.0 + o.margin).max(3.0 * o.t + 4.0);
    let tall = high.max(side);
    let h = y0 + tall + o.margin;
    let mut area = area_of(outline(&o.shape, a, h, o.radius));
    let edge = span(&area)[3];
    let mut out = Card::default();
    if o.motif.len() > 2 && o.spot == "top" {
        // Fühler und andere Spitzen unter 1,5 mm fallen weg, sie brechen ab
        let m = soften(&put(&o.motif, [0.0, 0.0], o.size, 0.0), 0.75, (o.tool / 2.0).max(0.3));
        let b = bounds(&m);
        // so weit steckt es hinter der Karte, dass es fest sitzt, höchstens ein Drittel und nie in der Schrift
        let high = b[3] - b[1];
        let top = area[0][0].clone();
        // breiteste Stelle, die Karte und Motiv gemeinsam haben, als Teil der Breite des Motivs
        let seat = |f: f64| {
            let both = |k: usize| (0..80).map(|i| b[0] + (b[2] - b[0]) * (i as f64 + 0.5) / 80.0).filter(|x| { let y = f * high * k as f64 / 5.0; gap(&m, [*x, b[1] + y]) > 0.0 && gap(&top, [*x, edge - f * high + y - 0.05]) > 0.0 }).count();
            (1..=5).map(both).max().unwrap_or(0) as f64 / 80.0
        };
        let part = (5..=16).map(|i| i as f64 / 50.0).find(|f| seat(*f) > 0.45).unwrap_or(1.0 / 3.0);
        let deep = (part * high).min(edge - y0 - tall - 0.8);
        area = union(area, &[area_of(m.iter().map(|q| [q[0], q[1] + edge - deep - b[1]]).collect())])?;
        // Ritzen und kleine Löcher zwischen Motiv und Kante zu
        let ring = area.first().and_then(|p| p.first()).cloned().unwrap_or_default();
        let ring = tidy(soften(&ring, 0.0, (o.tool / 2.0).max(0.6)));
        // die Unterkante bleibt genau auf 0
        area = area_of(ring.into_iter().map(|q| if q[1].abs() < 0.02 { [q[0], 0.0] } else { q }).collect());
    }
    let mut marks: Multi = vec![];
    if left {
        marks.extend(area_of(put(&o.motif, [-a + o.margin + side / 2.0, y0 + tall / 2.0], side, 0.0)));
    }
    if !text.is_empty() {
        let t = span(text);
        let mid = [-a + o.margin + side + gapx + (2.0 * a - 2.0 * o.margin - side - gapx) / 2.0, y0 + tall / 2.0];
        let put = moved(text, [mid[0] - (t[0] + t[2]) / 2.0, mid[1] - (t[1] + t[3]) / 2.0]);
        if o.open {
            area = cut(area, &[put])?;
            (area, _, out.loose) = hold(area, o.link, true, high.max(1.0))?;
        } else {
            marks.extend(put);
        }
    }
    // Schlitze von unten, etwas mehr als halb so hoch wie der Fuß
    out.feet = if o.feet > 1 { vec![-0.6 * a, 0.6 * a] } else { vec![0.0] };
    let s = (o.t + o.play) / 2.0;
    let slots: Vec<Multi> = out.feet.iter().map(|x| area_of(slot(x - s, -1.0, x + s, (o.fh + o.play) / 2.0, o.tool, [false, false, true, true]))).collect();
    area = cut(area, &slots)?;
    if out.loose == 0 {
        out.loose = area.len().saturating_sub(1);
    }
    out.thin = thinnest(&area);
    let b = span(&area);
    out.size = [b[2] - b[0], b[3] - b[1]];
    (out.area, out.marks) = (area, marks);
    Ok(out)
}
/// Fuß: flacher Bogen, der Schlitz kommt von oben; Mitte x = 0
pub fn foot(o: &Opts) -> Result<Multi, String> {
    let s = (o.t + o.play) / 2.0;
    let body = soften(&panel("arch", o.fl, o.fh), 0.5, 0.0);
    cut(area_of(body), &[area_of(slot(-s, (o.fh - o.play) / 2.0, s, o.fh + 1.0, o.tool, [true, true, false, false]))])
}

/// Anhänger für ein Glas: `form` (beliebige Größe) mit der größten Seite `w`, `stem` = Dicke des Stiels
#[derive(Clone, Debug, PartialEq)]
pub struct Glass {
    pub form: Vec<XY>,
    pub w: f64,
    pub stem: f64,
    pub web: f64,
    pub tool: f64,
}
/// Fläche und das Feld für den Namen unter dem Loch (Verhältnis Breite : Höhe = `ratio`); `None` = zu klein
pub fn glass(g: &Glass, ratio: f64) -> Result<Option<(Multi, [f64; 4])>, String> {
    let b = bounds(&g.form);
    let k = g.w / (b[2] - b[0]).max(b[3] - b[1]);
    let form = soften(&put(&g.form, [-(b[0] + b[2]) / 2.0 * k, -(b[1] + b[3]) / 2.0 * k], k, 0.0), 1.0, (g.tool / 2.0).max(0.5));
    let b = bounds(&form);
    // Loch etwas weiter als der Stiel, so weit oben wie möglich
    let r = 0.5 * g.stem + 1.0;
    let Some(y) = (0..200).map(|i| b[3] - (b[3] - b[1]) * i as f64 / 200.0).find(|y| gap(&form, [0.0, *y]) >= r + g.web) else { return Ok(None) };
    // größtes Feld mit diesem Verhältnis darunter
    let mut best: Option<[f64; 4]> = None;
    let top = y - r - g.web;
    for i in 1..60 {
        let c = b[1] + (top - b[1]) * i as f64 / 60.0;
        let fits = |h: f64| {
            let w = h * ratio;
            let q = [-w / 2.0, c - h / 2.0, w / 2.0, c + h / 2.0];
            q[3] <= top && (0..=8).all(|k| { let s = k as f64 / 8.0; [[q[0] + w * s, q[1]], [q[0] + w * s, q[3]], [q[0], q[1] + h * s]].iter().all(|p| gap(&form, *p) >= g.web) })
        };
        let (mut lo, mut hi) = (0.0, g.w);
        for _ in 0..24 {
            let m = (lo + hi) / 2.0;
            if fits(m) { lo = m } else { hi = m }
        }
        if lo > 1.0 && best.is_none_or(|b| lo > b[3] - b[1]) {
            best = Some([-lo * ratio / 2.0, c - lo / 2.0, lo * ratio / 2.0, c + lo / 2.0]);
        }
    }
    let Some(field) = best else { return Ok(None) };
    // der Schlitz ist so weit wie der Stiel und läuft nach oben hinaus
    let s = g.stem / 2.0 + 0.2;
    let hole = union(area_of(circle([0.0, y], r)), &[rect(-s, y, s, b[3] + 1.0)])?;
    let area = cut(area_of(form), &[hole])?;
    // dünne Hörner neben dem Schlitz (Glocke, Stiel am Kürbis) fallen weg
    let big = area.iter().filter_map(|p| p.first()).max_by(|a, b| crate::polyoffset::polygon_area(a).abs().total_cmp(&crate::polyoffset::polygon_area(b).abs()));
    let Some(big) = big else { return Ok(None) };
    let clean = tidy(soften(&big[..big.len() - 1], 0.49 * g.web, 0.0));
    Ok((clean.len() > 2).then(|| (area_of(clean), field)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::{clash, inside, Piece, Place};

    fn defaults() -> Opts {
        Opts { shape: "plate".into(), margin: 6.0, radius: 5.0, motif: vec![], size: 20.0, spot: "top".into(), open: false, link: 1.5, feet: 1, fl: 34.0, fh: 14.0, t: 3.0, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_card_stands_in_its_feet() {
        let ring = cut(area_of(circle([0.0, 0.0], 7.0)), &[area_of(circle([0.0, 0.0], 4.0))]).unwrap();
        for shape in SHAPES {
            for spot in SPOTS {
                for (open, feet, t, tool, wide) in [(false, 1, 3.0, 0.0, 60.0), (true, 2, 3.0, 0.0, 60.0), (true, 1, 4.0, 2.0, 14.0), (false, 2, 6.0, 3.0, 90.0)] {
                    let o = Opts { shape: shape.into(), spot: spot.into(), open, feet, t, tool, motif: circle([0.0, 0.0], 0.5), ..defaults() };
                    let c = card(&o, &ring, wide, 14.0).unwrap();
                    let name = format!("{shape} {spot} {open} {feet}");
                    assert_eq!((c.area.len(), c.loose, c.feet.len()), (1, 0, feet), "{name}");
                    let th = c.thin.unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 1.4, "{name}: {th:?}");
                    assert!(c.marks.iter().flatten().flatten().all(|q| inside(&c.area, q[0], q[1])), "{name}");
                    assert_eq!(c.marks.len(), (!open) as usize + (spot == "left") as usize, "{name}");
                    let f = foot(&o).unwrap();
                    assert!(f.len() == 1 && thinnest(&f).is_none_or(|q| q.0 > 2.0), "{name}: {:?}", thinnest(&f));
                    // zusammengesteckt: beide stehen auf dem Tisch
                    let list = [Piece::new("card", c.area.clone(), vec![Place::front([0.0; 3])]), Piece::new("foot", f, c.feet.iter().map(|x| Place::side([x - t / 2.0, -t / 2.0, 0.0])).collect())];
                    assert_eq!(clash(&list, t, 0.02), None, "{name}");
                    assert!(list.iter().all(|p| span(&p.area)[1].abs() < 1e-9), "{name}");
                }
            }
        }
    }
    /// Motive aus allen Themen auf jeder Karte: nichts Dünnes und keine Ritzen, und mehr als die Hälfte ragt heraus
    #[test]
    fn every_motif_holds_on_the_card() {
        let mut bad = vec![];
        for theme in &crate::boxpattern::IDS[..crate::boxpattern::FIGURES] {
            for name in crate::boxpattern::theme(theme).unwrap().0 {
                let motif = crate::boxpattern::tile(name).unwrap();
                let b = bounds(&motif);
                for shape in SHAPES {
                    let o = Opts { shape: shape.into(), motif: motif.clone(), size: 24.0, ..defaults() };
                    let c = card(&o, &rect(0.0, 0.0, 70.0, 14.0), 70.0, 14.0).unwrap();
                    let plain = card(&Opts { spot: "none".into(), ..o.clone() }, &rect(0.0, 0.0, 70.0, 14.0), 70.0, 14.0).unwrap();
                    let (th, out) = (c.thin.unwrap_or((99.0, [0.0; 2])), (c.size[1] - plain.size[1]) / (b[3] - b[1]) / 24.0);
                    if th.0 < 1.4 || out < 0.5 || c.area.len() != 1 || c.area[0].len() != 1 {
                        bad.push(format!("{theme} {name} {shape}: {:.2} {:.1?}, {out:.2}, {}", th.0, th.1, c.area[0].len()));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    /// von Hand: 60 + 2 · 6 breit; unten 7 + 2,4 frei, 14 hoch, 6 Rand = 29,4; der Kreis (20) steckt ein Zehntel dahinter
    #[test]
    fn sizes_by_hand() {
        let c = card(&Opts { spot: "none".into(), ..defaults() }, &rect(0.0, 0.0, 60.0, 14.0), 60.0, 14.0).unwrap();
        assert!((c.size[0] - 72.0).abs() < 1e-6 && (c.size[1] - 29.4).abs() < 1e-6, "{:?}", c.size);
        let c = card(&Opts { motif: circle([0.0, 0.0], 0.5), ..defaults() }, &rect(0.0, 0.0, 60.0, 14.0), 60.0, 14.0).unwrap();
        assert!((c.size[1] - (29.4 + 18.0)).abs() < 0.05, "{:?}", c.size);
    }
    #[test]
    fn a_tag_goes_around_the_stem() {
        for form in FORMS {
            for tool in [0.0, 2.0] {
                let g = Glass { form: crate::boxpattern::tile(form).unwrap(), w: 60.0, stem: 8.0, web: 3.0, tool };
                let (a, f) = glass(&g, 3.0).unwrap().unwrap_or_else(|| panic!("{form}"));
                assert_eq!((a.len(), a[0].len()), (1, 1), "{form}");
                assert!(f[2] - f[0] > 20.0 && ((f[2] - f[0]) / (f[3] - f[1]) - 3.0).abs() < 1e-6, "{form}: {f:?}");
                assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&a, f[k[0]], f[k[1]])), "{form}");
                let th = thinnest(&a).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 2.9, "{form}: {th:?}");
                // der Stiel (Ø 8) kommt von oben bis in das Loch
                let b = span(&a);
                let ring = &a[0][0];
                let low = (0..600).map(|i| b[3] + 5.0 - i as f64 / 10.0).find(|y| inside(&a, 0.0, *y)).unwrap();
                assert!((0..40).map(|i| b[3] + 5.0 - i as f64).take_while(|y| *y > low + 5.1).all(|y| gap(&ring[..ring.len() - 1], [0.0, y]) < -3.9), "{form}");
            }
        }
        assert!(glass(&Glass { form: circle([0.0, 0.0], 0.5), w: 14.0, stem: 8.0, web: 3.0, tool: 0.0 }, 3.0).unwrap().is_none());
    }
}
