//! FEUERKORB aus Blech (oder eine offene Kiste aus Holz): vier Wände stecken an den Ecken mit halben Schlitzen ineinander, dazwischen
//! hängt ein Rost mit Laschen in der vorderen und hinteren Wand. Nichts wird geschweißt, alles lässt sich wieder auseinandernehmen.
//! Aufbau: vorn und hinten hinstellen, Rost dazwischen, dann links und rechts von oben einstecken.
//!
//! Lage: Mitte bei x = y = 0, der Boden ist z = 0. w, d = innen zwischen den Wänden.
use crate::boxgen::{Panel, Pt2};
use crate::boxpattern::fill;
use crate::flatkit::{area_of, cut, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    /// Überstand der Wände an den Ecken
    pub over: f64,
    /// Höhe des Rosts über dem Boden
    pub foot: f64,
    /// Breite der Luftschlitze im Rost, Steg dazwischen
    pub air: f64,
    pub bar: f64,
    pub grips: bool,
    /// Formen (Ø 1): klein als Muster, `big` = eine große in der Mitte jeder Wand
    pub shapes: Vec<Vec<XY>>,
    pub big: bool,
    pub size: f64,
    pub web: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Basket {
    pub pieces: Vec<Piece>,
    /// Löcher im Muster der vorderen Wand
    pub holes: usize,
    /// Blech je Korb in mm² (ohne Abfall)
    pub sheet: f64,
}

/// eigene Flamme, Ø 1 um die Mitte
pub fn flame() -> Vec<XY> {
    let c = [[0.0, -0.5], [0.2, -0.46], [0.32, -0.3], [0.33, -0.1], [0.25, 0.08], [0.2, 0.0], [0.15, -0.04], [0.14, 0.14], [0.05, 0.32], [-0.05, 0.5], [-0.05, 0.3], [-0.14, 0.14], [-0.27, -0.02], [-0.33, -0.18], [-0.29, -0.35], [-0.17, -0.47]];
    // weich verbunden, die Spitzen oben bleiben spitz genug
    let n = c.len();
    let mut p: Vec<XY> = vec![];
    for i in 0..n {
        let (a, b, d, e) = (c[(i + n - 1) % n], c[i], c[(i + 1) % n], c[(i + 2) % n]);
        for k in 0..6 {
            let t = k as f64 / 6.0;
            p.push([0, 1].map(|q| 0.5 * (2.0 * b[q] + (d[q] - a[q]) * t + (2.0 * a[q] - 5.0 * b[q] + 4.0 * d[q] - e[q]) * t * t + (3.0 * b[q] - a[q] - 3.0 * d[q] + e[q]) * t * t * t)));
        }
    }
    p
}

pub fn basket(o: &Opts) -> Result<Basket, String> {
    let (t, h, tool, p) = (o.t, o.h, o.tool, o.play / 2.0);
    let foot = o.foot.max(3.0 * t).min(h * 0.5);
    let over = o.over.max(3.0 * t);
    let at = tabs(o.w, 200.0_f64.min(o.w / 2.0), t);
    let mut out = Basket::default();

    // eine Wand: innere Länge `a`; `open_top` = Schlitze von oben (vorn und hinten), sonst von unten
    let mut wall = |a: f64, open_top: bool| -> Result<Multi, String> {
        let l = a + 2.0 * (t + over);
        let r = (over * 0.4).min(12.0);
        let mut body = area_of(round_rect(0.0, 0.0, l, h, r));
        let leg = over + t + (4.0 * t).max(a * 0.08).max(20.0);
        let high = foot - (3.0 * t).max(10.0);
        if high > 5.0 && l - 2.0 * leg > 20.0 {
            body = cut(body, &[area_of(round_rect(leg, -high, l - leg, high, (high * 0.9).min((l - 2.0 * leg) / 2.2)))])?;
        }
        let mut cuts: Vec<Multi> = vec![];
        for x in [over + t / 2.0, l - over - t / 2.0] {
            let (y0, y1) = if open_top { (h / 2.0 - p, h + 1.0) } else { (-1.0, h / 2.0 + p) };
            let s = area_of(crate::flatkit::slot(x - t / 2.0 - p, y0, x + t / 2.0 + p, y1, tool, [true; 4]));
            cuts.push(s);
        }
        let x0 = over + t;
        if open_top {
            cuts.extend(mortises([x0, foot + t / 2.0], false, &at, t, o.play, tool));
        }
        let mut top = h;
        let grip = o.grips && !open_top;
        if grip {
            // Griff: 100 × 30, unter der Oberkante bleiben 25 mm
            let (gw, gh) = (100.0_f64.min(a * 0.5), 30.0_f64.min(h * 0.15));
            let edge = (6.0 * t).clamp(12.0, 25.0);
            cuts.push(area_of(round_rect(l / 2.0 - gw / 2.0, h - edge - gh, l / 2.0 + gw / 2.0, h - edge, gh / 2.0 - 0.01)));
            top = h - edge - gh;
        }
        let area = plate(body, &cuts)?;
        // Feld zwischen den Ecken, über dem Rost
        let f = [x0, foot + t, l - x0, top];
        let mut open: Vec<Multi> = vec![];
        let soft = |s: Vec<XY>| area_of(if tool > 0.0 { soften(&s, tool / 2.0, 0.0) } else { s });
        if o.big && !o.shapes.is_empty() {
            let m = (3.0 * t).max(15.0);
            let s = &o.shapes[0];
            let b = s.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
            let k = ((f[2] - f[0] - 2.0 * m) / (b[2] - b[0])).min((f[3] - f[1] - 2.0 * m) / (b[3] - b[1]));
            if k > 20.0 {
                let c = [(f[0] + f[2]) / 2.0 - (b[0] + b[2]) / 2.0 * k, (f[1] + f[3]) / 2.0 - (b[1] + b[3]) / 2.0 * k];
                open.push(soft(s.iter().map(|q| [q[0] * k + c[0], q[1] * k + c[1]]).collect()));
            }
        } else if !o.shapes.is_empty() {
            let pn = Panel { name: "side".into(), w: l, h, pts: [[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]].iter().map(|q| Pt2 { x: q[0], y: q[1] }).collect(), holes: None, lines: None, at: None, wrap: None };
            // Rand rundum: so breit wie der Steg, mindestens 2 Blechdicken (`fill` nimmt 2 · Dicke + Steg)
            open.extend(fill(&pn, (t - o.web / 2.0).max(0.0), o.size, o.web, &o.shapes, None, false, None).into_iter().map(|r| soft(r.iter().map(|q| [q.x, q.y]).collect())));
        }
        if open_top {
            out.holes = open.len();
        }
        plate(area, &open)
    };
    let (front, side) = (wall(o.w, true)?, wall(o.d, false)?);

    // --- Rost: 1 mm Luft zu den Seiten, Laschen nach vorn und hinten
    let (hw, hd) = (o.w / 2.0, o.d / 2.0);
    let q = hd - 1.0;
    let mut lug = tenons([-hw, -q], [hw, -q], &at, t + 1.0);
    lug.extend(tenons([hw, q], [-hw, q], &at.iter().map(|q| [o.w - q[1], o.w - q[0]]).collect::<Vec<_>>(), t + 1.0));
    let body = with_tenons(rect(1.0 - hw, -q, hw - 1.0, q), &lug, tool)?;
    let mut air: Vec<Multi> = vec![];
    let (gap, bar) = (o.air.max(tool), o.bar.max(2.0 * t));
    let rim = bar.max(12.0);
    // Reihen quer, je Reihe Schlitze von höchstens 120 mm
    let rows = ((2.0 * q - 2.0 * rim + bar) / (gap + bar)).floor().max(0.0) as usize;
    let long = 2.0 * (hw - 1.0) - 2.0 * rim;
    let cols = ((long + bar) / 120.0).ceil().max(1.0);
    let sl = (long - (cols - 1.0) * bar) / cols;
    if sl > gap {
        let y0 = -(rows as f64 * (gap + bar) - bar) / 2.0;
        for j in 0..rows {
            for i in 0..cols as usize {
                let (x, y) = (-long / 2.0 + i as f64 * (sl + bar), y0 + j as f64 * (gap + bar));
                air.push(area_of(round_rect(x, y, x + sl, y + gap, gap / 2.0 - 0.01)));
            }
        }
    }
    let grate = plate(body, &air)?;

    let e = t + over;
    out.pieces.push(Piece::new("fireWall", front, vec![
        Place { o: [-hw - e, -hd, 0.0], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
        Place { o: [hw + e, hd, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] },
    ]));
    out.pieces.push(Piece::new("fireSide", side, vec![
        Place { o: [hw, -hd - e, 0.0], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] },
        Place { o: [-hw, hd + e, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] },
    ]));
    out.pieces.push(Piece::new("fireGrate", grate, vec![Place::flat([0.0, 0.0, foot])]));
    out.sheet = out.pieces.iter().map(|p| crate::flatkit::material(&p.area) * p.at.len() as f64).sum();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 350.0, d: 350.0, h: 320.0, t: 3.0, play: 0.6, over: 30.0, foot: 80.0, air: 10.0, bar: 14.0, grips: true, shapes: vec![flame()], big: false, size: 45.0, web: 14.0, tool: 0.0 }
    }
    #[test]
    fn every_basket_fits_together() {
        for (w, d, h, t, tool) in [(350.0, 350.0, 320.0, 3.0, 0.0), (600.0, 300.0, 400.0, 4.0, 0.0), (150.0, 150.0, 160.0, 2.0, 0.0), (300.0, 250.0, 250.0, 6.0, 6.0)] {
            for big in [false, true] {
                for grips in [false, true] {
                    let o = Opts { w, d, h, t, tool, big, grips, foot: h * 0.25, size: if w < 200.0 { 30.0 } else { 45.0 }, ..defaults() };
                    let b = basket(&o).unwrap();
                    let name = format!("{w} {h} {t} {big} {grips}");
                    assert_eq!(clash(&b.pieces, t, 0.03), None, "{name}");
                    for p in &b.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 2.0 * t - 0.1, "{name} {}: {th:?}", p.name);
                    }
                    assert!(if big { b.holes == 1 } else { b.holes > if w < 200.0 { 0 } else { 3 } }, "{name}: {}", b.holes);
                }
            }
        }
    }
    /// von Hand: Wand = 350 innen + 2 · (3 + 30), Schlitze bis zur halben Höhe
    #[test]
    fn sizes_by_hand() {
        let b = basket(&Opts { shapes: vec![], grips: false, ..defaults() }).unwrap();
        assert_eq!(span(&b.pieces[0].area).map(|v| (v * 100.0).round() / 100.0), [0.0, 0.0, 416.0, 320.0]);
        // Rost: 348 breit, mit Laschen 350 + 2 · 3 tief
        let s = span(&b.pieces[2].area);
        assert!((s[2] - 174.0).abs() < 1e-6 && (s[3] - 178.0).abs() < 1e-6, "{s:?}");
        assert_eq!(b.pieces[2].at[0].o[2], 80.0);
        // unten offen sind nur die Schlitze der Seiten, oben nur die von vorn und hinten
        let ends = |m: &Multi, y: f64| m[0][0].windows(2).filter(|w| (w[0][1] - y).abs() < 1e-6 && (w[1][1] - y).abs() < 1e-6).count();
        assert_eq!((ends(&b.pieces[0].area, 320.0), ends(&b.pieces[1].area, 320.0)), (3, 1));
        assert_eq!((ends(&b.pieces[0].area, 0.0), ends(&b.pieces[1].area, 0.0)), (2, 4));
    }
    #[test]
    fn the_flame_is_one_clean_outline() {
        let f = flame();
        let b = f.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
        assert!(b[0] > -0.4 && b[2] < 0.4 && b[1] > -0.52 && b[3] < 0.52, "{b:?}");
        // vereinigt mit sich selbst bleibt es ein Stück ohne Loch
        let m = crate::polyclip::run(crate::polyclip::Op::Union, &[area_of(f)]).unwrap();
        assert_eq!((m.len(), m[0].len()), (1, 1));
    }
}
