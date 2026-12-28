//! DAUERKALENDER, zwei weitere Bauarten:
//! * Scheiben: drei runde Scheiben übereinander auf einer Schraube, außen die Tage, dann die Monate, innen die Wochentage. Eine feste
//!   Leiste davor zeigt mit drei Fenstern das Datum. Der gewellte Rand jeder Scheibe steht frei, daran dreht man sie.
//! * Stecker: Tafel mit einem Schlitz unter jedem Tag, Monat und Wochentag; drei kleine Stecker aus demselben Holz zeigen das Datum.
//!
//! Welt: x nach rechts, y nach hinten, z nach oben; die Vorderseite zeigt nach −y.
use crate::flatkit::{area_of, circle, moved, rect, round_rect, soften, union, XY};
use crate::kit::{mortises, plate, Piece, Place};
use crate::percal::{same_size, Built, Glyphs};
use crate::polyclip::Multi;
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct Discs {
    /// Ø der größten Scheibe
    pub size: f64,
    /// Ø der Schraube in der Mitte
    pub bolt: f64,
    pub t: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Pegs {
    pub w: f64,
    pub radius: f64,
    pub hole: f64,
    pub t: f64,
    /// Spiel der Stecker im Schlitz
    pub play: f64,
    pub tool: f64,
}

fn spun(m: &Multi, a: f64, d: XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| crate::flatkit::turned(r.clone(), a, d)).collect()).collect()
}
/// runde Scheibe mit flachen Wellen als Griff
fn wavy(r: f64) -> Vec<XY> {
    let n = ((2.0 * PI * r / 14.0).round() as usize).max(12);
    let a = (0.012 * r).clamp(0.6, 1.2);
    (0..16 * n).map(|i| 2.0 * PI * i as f64 / (16 * n) as f64).map(|k| [(r - a + a * (k * n as f64).cos()) * k.cos(), (r - a + a * (k * n as f64).cos()) * k.sin()]).collect()
}

pub fn discs(o: &Discs, g: Glyphs, months: &[String], days: &[String], line: &str) -> Result<Built, String> {
    let (big, t) = (o.size / 2.0, o.t);
    let rim = 3.0f64.max(0.03 * big);
    let bolt = (o.bolt + 0.3).max(o.tool) / 2.0;
    // Breite der Ringe: Tage, Monate, Wochentage
    let left = big - (bolt + 6.0f64.max(2.0 * t));
    let (a, b) = (0.26 * left, 0.40 * left);
    let edge = [big, big - a, big - a - b];
    let floor = [big - a, big - a - b, big - left];
    if left < 30.0 {
        return Err("small".into());
    }
    let numbers: Vec<String> = (1..=31).map(|d| d.to_string()).collect();
    let mut out = Built::default();
    // Fenster und Schrift liegen oben (bei 90°); jeder Text ist um seine Stelle gedreht. Im Bild steht der 24. Dezember
    let show = [23usize, 11, 3];
    let mut windows: Vec<Multi> = vec![];
    for (k, labels) in [&numbers[..], months, days].iter().enumerate() {
        let n = labels.len().max(1);
        let (r0, r1) = (floor[k] + if k == 2 { 0.0 } else { 1.5 }, edge[k] - rim);
        let mid = (r0 + r1) / 2.0;
        let step = 2.0 * PI / n as f64;
        // Feld eines Textes: innen ist weniger Platz
        let wide = (2.0 * (r0 + 0.15 * (r1 - r0)) * (step / 2.0).tan().min(1.6)).min(1.5 * mid);
        let (bw, bh) = (0.8 * wide, 0.62 * (r1 - r0));
        let marks: Vec<Multi> = same_size(g, labels, bw, bh).iter().enumerate().map(|(i, m)| { let w = -(i as f64) * step; spun(m, w, [-mid * w.sin(), mid * w.cos()]) }).collect();
        let turn = show[k].min(n - 1) as f64 * step;
        let disc = plate(area_of(wavy(edge[k])), &[area_of(circle([0.0; 2], bolt))])?;
        let mut p = Piece::new(["pcalDays", "pcalMonths", "pcalWeek"][k], disc, vec![Place { o: [0.0, -(k as f64) * t, big], u: [turn.cos(), 0.0, turn.sin()], v: [-turn.sin(), 0.0, turn.cos()] }]);
        p.marks = marks.concat();
        out.pieces.push(p);
        if k == 0 {
            out.pitch = wide;
        }
        // Fenster: über dem Text, unter den Nachbarn
        let (ww, wh) = (wide.min(0.94 * wide + 1.0) / 2.0, (0.80 * (r1 - r0)).max(o.tool) / 2.0);
        windows.push(area_of(round_rect(-ww, mid - wh, ww, mid + wh, (0.2 * wh).max(o.tool / 2.0).min(ww.min(wh) - 0.01))));
    }
    // --- Rückwand: breiter Fuß, die Scheiben schauen oben und an den Seiten über, damit man sie greifen kann
    let base = 0.16 * o.size + 14.0;
    let back_w = 1.24 * big;
    let post = crate::flatkit::span(&windows[2])[2].max(crate::flatkit::span(&windows[1])[2]).max(crate::flatkit::span(&windows[0])[2]) + (1.2 * t).max(5.0);
    // die Zeiger-Leiste ist oben an der Rückwand fest: ein Klotz aus drei Lagen über den Scheiben
    let head = (3.0 * t).max(16.0);
    let top = big + head + 2.0;
    let foot = (2.0 * t).max(12.0);
    let z0 = -big - base;
    let back = union(area_of(round_rect(-back_w / 2.0, z0 + t, back_w / 2.0, 0.55 * big, 10.0)), &[area_of(round_rect(-post, -10.0, post, top, 5.0))])?;
    // Zapfen unten in den Fuß
    let tab = [[-0.36 * back_w, -0.14 * back_w], [0.14 * back_w, 0.36 * back_w]];
    let back = crate::kit::with_tenons(back, &crate::kit::tenons([-back_w / 2.0, z0 + t], [back_w / 2.0, z0 + t], &tab.map(|q| [q[0] + back_w / 2.0, q[1] + back_w / 2.0]), t), o.tool)?;
    let back = plate(back, &[area_of(circle([0.0; 2], bolt))])?;
    let up = |y: f64| Place::front([0.0, y, big]);
    let mut p = Piece::new("pcalBack", back, vec![up(t)]);
    if !line.trim().is_empty() {
        let m = &same_size(g, &[line.trim().to_string()], 0.86 * back_w, 0.42 * base)[0];
        p.marks = moved(m, [0.0, -big - 0.52 * base]);
    }
    out.pieces.insert(0, p);
    out.pieces.push(Piece::new("pcalBlock", area_of(round_rect(-post, big + 1.5, post, top, 3.0)), (0..3).map(|i| up(-(i as f64) * t)).collect()));
    let hand = union(area_of(round_rect(-post, -bolt - (2.0 * t).max(8.0), post, top, 5.0)), &[])?;
    windows.push(area_of(circle([0.0; 2], bolt)));
    out.pieces.push(Piece::new("pcalHand", plate(hand, &windows)?, vec![up(-3.0 * t)]));
    // --- Fuß: liegt auf dem Tisch
    let (d0, d1) = (0.30 * o.size, 0.22 * o.size);
    let fw = back_w + 2.0 * foot;
    let slots = mortises([-back_w / 2.0, t / 2.0], false, &tab.map(|q| [q[0] + back_w / 2.0, q[1] + back_w / 2.0]), t, 0.1, o.tool);
    let fz = big + z0;
    out.pieces.push(Piece::new("pcalFoot", plate(area_of(round_rect(-fw / 2.0, -d0, fw / 2.0, d1, 10.0)), &slots)?, vec![Place::flat([0.0, 0.0, fz])]));
    out.size = [2.0 * big, big + top - fz, d0 + d1];
    Ok(out)
}

pub fn pegs(o: &Pegs, g: Glyphs, months: &[String], days: &[String], line: &str) -> Result<Built, String> {
    let (w, t) = (o.w, o.t);
    let m = (0.045 * w).max(10.0);
    let inner = w - 2.0 * m;
    // Stecker: breiter Kopf vorn, ein schmaler Zapfen steckt im Schlitz
    let long = (0.026 * w).max(1.6 * t).max(o.tool + 1.0);
    // Reihen: Titel, Monate (2 × 6), Tage (3 × 8 + 7), Wochentage
    let numbers: Vec<String> = (1..=31).map(|d| d.to_string()).collect();
    let cell = inner / 8.0;
    // Höhe einer Reihe: Schrift, Schlitz, Luft
    let text = (0.36 * cell).min(0.05 * w);
    let row = text + (0.3 * text).max(3.0) + t + o.play + (0.55 * text).max(6.0);
    let title = if line.trim().is_empty() { 0.0 } else { 0.10 * w };
    let hang = if o.hole > 0.0 { o.hole + 6.0 } else { 0.0 };
    let gap = 0.5 * row;
    let h = 2.0 * m + hang + title + 7.0 * row + 2.0 * gap;
    if cell < 14.0 || cell < long + 6.0 {
        return Err("small".into());
    }
    let mut out = Built { pitch: cell, size: [w, h, 2.0 * t], ..Default::default() };
    let (mut marks, mut cuts): (Multi, Vec<Multi>) = (vec![], vec![]);
    let mut spots: Vec<Vec<XY>> = vec![];
    let mut y = h - m - hang - title;
    let mut lay = |labels: &[String], per: usize, y: &mut f64| {
        let n = labels.len().max(1);
        let step = inner / per as f64;
        let mut at = vec![];
        let big = same_size(g, labels, 0.84 * step, text);
        for (i, l) in big.iter().enumerate() {
            let (r, c) = (i / per, i % per);
            // die letzte Reihe steht in der Mitte
            let here = if r == (n - 1) / per { n - r * per } else { per };
            let q = [w / 2.0 + (c as f64 - (here as f64 - 1.0) / 2.0) * step, *y - r as f64 * row];
            marks.extend(moved(l, [q[0], q[1] - text / 2.0]));
            let s = [q[0], q[1] - text - (0.3 * text).max(3.0) - t / 2.0];
            cuts.extend(mortises([s[0] - long / 2.0, s[1]], false, &[[0.0, long]], t, o.play, o.tool));
            at.push(s);
        }
        *y -= (n.div_ceil(per)) as f64 * row + gap;
        at
    };
    for (labels, per) in [(months, 6), (&numbers[..], 8), (days, 7)] {
        spots.push(lay(labels, per, &mut y));
    }
    if title > 0.0 {
        marks.extend(moved(&same_size(g, &[line.trim().to_string()], 0.8 * inner, 0.62 * title)[0], [w / 2.0, h - m - hang - 0.42 * title]));
    }
    if o.hole > 0.0 {
        let r = o.hole.max(o.tool) / 2.0;
        cuts.extend([[m + 6.0, h - m], [w - m - 6.0, h - m]].map(|c| area_of(circle(c, r))));
    }
    let mut board = Piece::new("pcalBoard", plate(area_of(round_rect(0.0, 0.0, w, h, o.radius.max(0.5).min(0.2 * w))), &cuts)?, vec![Place::front([0.0, t, 0.0])]);
    board.marks = marks;
    out.pieces.push(board);
    // Stecker: steht quer zur Tafel, u = x, v nach vorn; Zapfen so lang wie die Tafel dick ist
    let head = (1.5 * long).min(cell - 3.0);
    let knob = soften(&[[-head / 2.0, 0.0], [head / 2.0, 0.0], [head / 2.0, 0.45 * head], [0.0, 0.95 * head], [-head / 2.0, 0.45 * head]], 1.2, 0.0);
    let area = union(area_of(knob), &[rect(-long / 2.0, -t + 0.3, long / 2.0, 0.2)])?;
    let show = [11usize, 23, 3];
    let at = spots.iter().zip(show).filter_map(|(s, i)| s.get(i.min(s.len().saturating_sub(1)))).map(|s| Place { o: [s[0], 0.0, s[1] + t / 2.0], u: [1.0, 0.0, 0.0], v: [0.0, -1.0, 0.0] }).collect();
    out.pieces.push(Piece { tint: Some([0x7a, 0x3b, 0x1e]), ..Piece::new("pcalPeg", area, at) });
    out.size[2] = t + 0.95 * head;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};
    use crate::percal::test_text::{blocks, names};

    fn check(name: &str, b: &Built, t: f64) {
        assert_eq!(clash(&b.pieces, t, 0.03), None, "{name}");
        for p in &b.pieces {
            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
            let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
            assert!(th.0 > 1.9, "{name} {}: {th:?}", p.name);
            for m in &p.marks {
                let q = span(&vec![m.clone()]);
                assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&p.area, q[k[0]], q[k[1]])), "{name} {}: {q:?}", p.name);
            }
        }
    }
    #[test]
    fn discs_turn_behind_the_windows() {
        for (size, t, tool) in [(180.0, 3.0, 0.0), (140.0, 3.0, 0.0), (300.0, 6.0, 3.0)] {
            let b = discs(&Discs { size, bolt: 4.0, t, tool }, &blocks, &names(12, 3), &names(7, 2), "Haus").unwrap();
            check(&format!("{size}"), &b, t);
            // „Haus“, 9 einstellige und 22 zweistellige Zahlen, 12 × 3 und 7 × 2 Zeichen
            assert_eq!(b.pieces.iter().map(|p| p.marks.len()).sum::<usize>(), 4 + 9 + 44 + 36 + 14);
            // im Fenster steht genau das eingestellte Datum: die Mitte des Textes liegt in der Öffnung, die der Nachbarn nicht
            let hand = b.pieces.iter().find(|p| p.name == "pcalHand").unwrap();
            for (name, i) in [("pcalDays", 23usize), ("pcalMonths", 11), ("pcalWeek", 3)] {
                let p = b.pieces.iter().find(|p| p.name == name).unwrap();
                // zu welchem Text gehört das Zeichen?
                let owner = |c: usize| match name { "pcalDays" => if c < 9 { c } else { 9 + (c - 9) / 2 }, "pcalMonths" => c / 3, _ => c / 2 };
                for (j, m) in p.marks.iter().enumerate().map(|(c, m)| (owner(c), m)) {
                    let q = span(&vec![m.clone()]);
                    let v = p.at[0].at((q[0] + q[2]) / 2.0, (q[1] + q[3]) / 2.0, 0.0);
                    let open = !inside(&hand.area, v[0], v[2] - size / 2.0) && v[0].abs() < span(&hand.area)[2] && v[2] > size / 2.0;
                    assert_eq!(open, i == j, "{size} {name} {j} {v:?}");
                }
            }
        }
        assert!(discs(&Discs { size: 60.0, bolt: 4.0, t: 3.0, tool: 0.0 }, &blocks, &names(12, 3), &names(7, 2), "").is_err());
    }
    #[test]
    fn every_day_has_its_slot() {
        for (w, t, tool, line) in [(260.0, 3.0, 0.0, "Haus"), (200.0, 3.0, 0.0, ""), (420.0, 6.0, 3.0, "x")] {
            let b = pegs(&Pegs { w, radius: 8.0, hole: 4.0, t, play: 0.2, tool }, &blocks, &names(12, 3), &names(7, 2), line).unwrap();
            check(&format!("{w}"), &b, t);
            // Rand, 12 + 31 + 7 Schlitze, zwei Löcher
            assert_eq!(b.pieces[0].area[0].len(), 1 + 50 + 2);
            assert_eq!(b.pieces[1].at.len(), 3);
        }
    }
}
