//! FEUERKORB aus Blech (oder eine offene Kiste aus Holz): vier Wände stecken an den Ecken mit halben Schlitzen ineinander, dazwischen
//! hängt ein Rost mit Laschen in der vorderen und hinteren Wand. Nichts wird geschweißt, alles lässt sich wieder auseinandernehmen.
//! Aufbau: vorn und hinten hinstellen, Rost dazwischen, dann links und rechts von oben einstecken.
//! Vier Bauarten: eckig, sechseckig (die Schlitze sind breiter, weil sich die Wände schräg kreuzen), ein kleiner Holzkocher mit
//! offener Vorderseite und Kerben für den Rauch unter dem Topf, und ein Korb mit abnehmbarem Grillrost obenauf.
//!
//! Lage: Mitte bei x = y = 0, der Boden ist z = 0. w, d = innen zwischen den Wänden.
use crate::boxgen::{Panel, Pt2};
use crate::boxpattern::fill;
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const KINDS: [&str; 4] = ["square", "hex", "stove", "grill"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// innen zwischen den Wänden; beim Sechseck zählt nur `w`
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
    /// Breite der Schlitze im Grillrost
    pub grid: f64,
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
    /// außen: Breite, Tiefe, Höhe
    pub size: [f64; 3],
}

/// übliche Maße je Bauart (Breite, Tiefe, Höhe, Blech, Überstand, Rosthöhe, Muster)
pub fn preset(kind: &str) -> Opts {
    let o = Opts { kind: "square".into(), w: 350.0, d: 350.0, h: 320.0, t: 3.0, play: 0.6, over: 30.0, foot: 80.0, air: 10.0, bar: 14.0, grid: 9.0, grips: true, shapes: vec![], big: false, size: 50.0, web: 14.0, tool: 0.0 };
    match kind {
        "hex" => Opts { kind: kind.into(), w: 420.0, h: 340.0, size: 45.0, ..o },
        "stove" => Opts { kind: kind.into(), w: 120.0, d: 120.0, h: 190.0, t: 2.0, over: 12.0, foot: 50.0, air: 7.0, bar: 8.0, size: 14.0, web: 9.0, grips: false, ..o },
        "grill" => Opts { kind: kind.into(), w: 380.0, d: 300.0, h: 340.0, foot: 90.0, ..o },
        _ => o,
    }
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

/// eine Wand: `a` = Länge innen, `lug` = Anfang der Innenseite vom Rand aus, `mid` und `sw` = Mitte und Breite der Schlitze
struct Side {
    a: f64,
    lug: f64,
    mid: f64,
    sw: f64,
    /// Schlitze von oben (hier hängt auch der Rost), sonst von unten
    top: bool,
    /// Öffnung zum Nachlegen statt Muster
    door: bool,
}
/// so weit stehen die Kerben für den Rauch in die Wand
fn notch(o: &Opts) -> f64 {
    if o.kind == "stove" { (0.07 * o.h).clamp(8.0, 20.0) } else { 0.0 }
}
/// Zapfen oben, auf denen der Grillrost sitzt: Mitte und Länge
fn pegs(a: f64, t: f64) -> Vec<XY> {
    let l = (0.12 * a).max(4.0 * t);
    [0.22, 0.78].map(|k| [k * a - l / 2.0, k * a + l / 2.0]).to_vec()
}
fn wall(o: &Opts, q: &Side, at: &[XY], foot: f64, over: f64) -> Result<(Multi, usize), String> {
    let (t, h, tool, p) = (o.t, o.h, o.tool, o.play / 2.0);
    let l = q.a + 2.0 * q.lug;
    let r = (over * 0.4).min(12.0);
    let mut body = area_of(round_rect(0.0, 0.0, l, h, r));
    let leg = q.lug + (4.0 * t).max(q.a * 0.08).max(20.0);
    let high = foot - (3.0 * t).max(10.0);
    if high > 5.0 && l - 2.0 * leg > 20.0 {
        body = cut(body, &[area_of(round_rect(leg, -high, l - leg, high, (high * 0.9).min((l - 2.0 * leg) / 2.2)))])?;
    }
    let mut cuts: Vec<Multi> = vec![];
    let p = p * q.sw / t;
    for x in [q.mid, l - q.mid] {
        let (y0, y1) = if q.top { (h / 2.0 - o.play / 2.0, h + 1.0) } else { (-1.0, h / 2.0 + o.play / 2.0) };
        cuts.push(area_of(crate::flatkit::slot(x - q.sw / 2.0 - p, y0, x + q.sw / 2.0 + p, y1, tool, [true; 4])));
    }
    let x0 = q.lug.max(q.mid + q.sw / 2.0);
    if q.top {
        cuts.extend(mortises([q.lug, foot + t / 2.0], false, at, t, o.play, tool));
    }
    let mut top = h;
    if o.grips && !q.top && o.kind != "stove" {
        // Griff: 100 × 30, unter der Oberkante bleiben 25 mm
        let (gw, gh) = (100.0_f64.min(q.a * 0.5), 30.0_f64.min(h * 0.15));
        let edge = (6.0 * t).clamp(12.0, 25.0);
        cuts.push(area_of(round_rect(l / 2.0 - gw / 2.0, h - edge - gh, l / 2.0 + gw / 2.0, h - edge, gh / 2.0 - 0.01)));
        top = h - edge - gh;
    }
    let n = notch(o);
    if n > 0.0 {
        // halbrunde Kerben im oberen Rand, dazwischen steht der Topf
        let k = ((q.a / (3.2 * n)).round() as usize).max(2);
        let step = q.a / k as f64;
        for i in 0..k {
            let x = q.lug + (i as f64 + 0.5) * step;
            if !(q.door && (x - l / 2.0).abs() < 0.3 * q.a + n) {
                cuts.push(area_of(circle([x, h], n)));
            }
        }
        top = h - n;
    }
    if o.kind == "grill" && q.top {
        let k: Vec<XY> = pegs(q.a, t).iter().map(|v| [l - q.lug - v[1], l - q.lug - v[0]]).collect();
        body = with_tenons(body, &tenons([l, h], [0.0, h], &k, t), 0.0)?;
    }
    if q.door {
        // Kocher: oben offen, damit lange Äste hineinragen; Grill: ein Fenster, der Rost liegt darüber
        let (hw, low) = (0.3 * q.a, foot + t + (3.0 * t).max(0.06 * h));
        let high = if o.kind == "stove" { h + 40.0 } else { foot + 0.72 * (h - foot) };
        if high - low < 25.0 {
            return Err("small".into());
        }
        cuts.push(area_of(round_rect(l / 2.0 - hw, low, l / 2.0 + hw, high, (0.25 * hw).max(tool / 2.0 + 0.1))));
    }
    let area = plate(body, &cuts)?;
    if q.door {
        return if area.len() == 1 { Ok((area, 0)) } else { Err("small".into()) };
    }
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
    let n = open.len();
    Ok((plate(area, &open)?, n))
}
/// Schlitze quer in Reihen bis |y| = `q`; `half(y)` = halbe Breite an dieser Stelle, je Reihe Schlitze von höchstens 120 mm
fn bars(q: f64, half: impl Fn(f64) -> f64, gap: f64, bar: f64) -> Vec<Multi> {
    let rim = bar.max(12.0);
    let rows = ((2.0 * q - 2.0 * rim + bar) / (gap + bar)).floor().max(0.0) as usize;
    let y0 = -(rows as f64 * (gap + bar) - bar) / 2.0;
    let mut air = vec![];
    for j in 0..rows {
        let y = y0 + j as f64 * (gap + bar);
        let long = 2.0 * half(y.abs().max((y + gap).abs())) - 2.0 * rim;
        let cols = ((long + bar) / 120.0).ceil().max(1.0);
        let sl = (long - (cols - 1.0) * bar) / cols;
        if sl > gap {
            for i in 0..cols as usize {
                let x = -long / 2.0 + i as f64 * (sl + bar);
                air.push(area_of(round_rect(x, y, x + sl, y + gap, gap / 2.0 - 0.01)));
            }
        }
    }
    air
}

pub fn basket(o: &Opts) -> Result<Basket, String> {
    let foot = o.foot.max(3.0 * o.t).min(o.h * 0.5);
    let over = o.over.max(3.0 * o.t);
    let mut out = if o.kind == "hex" { hex(o, foot, over)? } else { square(o, foot, over)? };
    out.sheet = out.pieces.iter().map(|p| crate::flatkit::material(&p.area) * p.at.len() as f64).sum();
    Ok(out)
}
fn square(o: &Opts, foot: f64, over: f64) -> Result<Basket, String> {
    let (t, h, tool) = (o.t, o.h, o.tool);
    let at = tabs(o.w, 200.0_f64.min(o.w / 2.0), t);
    let mut out = Basket { size: [o.w + 2.0 * (t + over), o.d + 2.0 * (t + over), h], ..Default::default() };
    let side = |a: f64, top: bool, door: bool| Side { a, lug: over + t, mid: over + t / 2.0, sw: t, top, door };
    let door = o.kind == "stove" || o.kind == "grill";
    let (rear, holes) = wall(o, &side(o.w, true, false), &at, foot, over)?;
    let (left, _) = wall(o, &side(o.d, false, false), &at, foot, over)?;
    out.holes = holes;

    // --- Rost: 1 mm Luft zu den Seiten, Laschen nach vorn und hinten
    let (hw, hd) = (o.w / 2.0, o.d / 2.0);
    let q = hd - 1.0;
    let mut lug = tenons([-hw, -q], [hw, -q], &at, t + 1.0);
    lug.extend(tenons([hw, q], [-hw, q], &at.iter().map(|q| [o.w - q[1], o.w - q[0]]).collect::<Vec<_>>(), t + 1.0));
    let body = with_tenons(rect(1.0 - hw, -q, hw - 1.0, q), &lug, tool)?;
    let grate = plate(body, &bars(q, |_| hw - 1.0, o.air.max(tool), o.bar.max(2.0 * t)))?;

    let e = t + over;
    let fronts = [Place { o: [-hw - e, -hd, 0.0], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }, Place { o: [hw + e, hd, 0.0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }];
    if door {
        let (f, _) = wall(o, &side(o.w, true, true), &at, foot, over)?;
        out.pieces.push(Piece::new("fireDoor", f, vec![fronts[0]]));
        out.pieces.push(Piece::new("fireWall", rear, vec![fronts[1]]));
    } else {
        out.pieces.push(Piece::new("fireWall", rear, fronts.to_vec()));
    }
    out.pieces.push(Piece::new("fireSide", left, vec![
        Place { o: [hw, -hd - e, 0.0], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] },
        Place { o: [-hw, hd + e, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] },
    ]));
    out.pieces.push(Piece::new("fireGrate", grate, vec![Place::flat([0.0, 0.0, foot])]));
    if o.kind == "grill" {
        // liegt auf allen vier Wänden, vier Zapfen halten ihn; links und rechts ein Loch für einen Haken
        let m = (3.0 * t).max(10.0);
        let (x, y) = (hw + t + m, hd + t + m);
        let (ear, wide) = (34.0, (0.4 * o.d).min(110.0));
        let mut body = area_of(round_rect(-x, -y, x, y, 8.0));
        body = crate::flatkit::union(body, &[area_of(round_rect(-x - ear, -wide / 2.0, x + ear, wide / 2.0, 12.0))])?;
        let mut cuts = bars(hd - 1.0, |_| hw - 1.0, o.grid.max(tool), (0.9 * o.grid).max(2.0 * t));
        for y in [-hd - t / 2.0, hd + t / 2.0] {
            cuts.extend(mortises([-hw, y], false, &pegs(o.w, t), t, o.play.max(0.4) + 0.4, tool));
        }
        let (gw, gh) = (0.62 * wide, 16.0);
        for x in [-x - ear / 2.0 + 1.0, x + ear / 2.0 - 1.0] {
            cuts.push(area_of(round_rect(x - gh / 2.0, -gw / 2.0, x + gh / 2.0, gw / 2.0, gh / 2.0 - 0.01)));
        }
        out.pieces.push(Piece::new("fireGrill", plate(body, &cuts)?, vec![Place::flat([0.0, 0.0, h])]));
        out.size = [out.size[0].max(2.0 * (x + ear)), out.size[1], h + t];
    }
    Ok(out)
}
fn hex(o: &Opts, foot: f64, over: f64) -> Result<Basket, String> {
    let (t, tool) = (o.t, o.tool);
    let hw = o.w / 2.0;
    // die Wände kreuzen sich unter 60°: so weit ist die Kreuzung von der Mitte weg und so breit der Schlitz
    let tan = (PI / 6.0).tan();
    let (a, c, sw) = (2.0 * hw * tan, (hw + t / 2.0) * tan, 3f64.sqrt() * t);
    let lug = c + sw / 2.0 + over - a / 2.0;
    let at = tabs(a, a, t);
    let side = |top: bool| Side { a, lug, mid: sw / 2.0 + over, sw, top, door: false };
    let (wt, holes) = wall(o, &side(true), &at, foot, over)?;
    let (wb, _) = wall(o, &side(false), &at, foot, over)?;
    let long = a + 2.0 * lug;
    // Wand mit der Außenseite nach außen; `k` in Schritten von 60°, 0 = vorn
    let place = |k: usize| {
        let (s, c) = (k as f64 * PI / 3.0).sin_cos();
        let (u, n) = ([c, s], [s, -c]);
        Place { o: [n[0] * hw - u[0] * long / 2.0, n[1] * hw - u[1] * long / 2.0, 0.0], u: [u[0], u[1], 0.0], v: [0.0, 0.0, 1.0] }
    };
    let q = hw - 1.0;
    // Ecken bei 0°, 60° …: flache Seiten unten und oben
    let ring: Vec<XY> = (0..6).map(|k| (k as f64 * PI / 3.0).sin_cos()).map(|(s, c)| [q / (PI / 6.0).cos() * c, q / (PI / 6.0).cos() * s]).collect();
    let mut lugs = vec![];
    for k in 0..3 {
        let (s, c) = (k as f64 * 2.0 * PI / 3.0).sin_cos();
        let (u, n) = ([c, s], [s, -c]);
        let p = |x: f64| [n[0] * q + u[0] * x, n[1] * q + u[1] * x];
        lugs.extend(tenons(p(-a / 2.0), p(a / 2.0), &at, t + 1.0));
    }
    let body = with_tenons(area_of(ring), &lugs, tool)?;
    let grate = plate(body, &bars(q, |y| (2.0 * q - y) * tan, o.air.max(tool), o.bar.max(2.0 * t)))?;
    Ok(Basket {
        holes,
        size: [2.0 * (hw + t) * (2.0 * tan) + 2.0 * over, long.max(2.0 * (hw + t)), o.h],
        pieces: vec![
            Piece::new("fireWall", wt, vec![place(0), place(2), place(4)]),
            Piece::new("fireSide", wb, vec![place(1), place(3), place(5)]),
            Piece::new("fireGrate", grate, vec![Place::flat([0.0, 0.0, foot])]),
        ],
        sheet: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { shapes: vec![flame()], size: 45.0, ..preset("square") }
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
    #[test]
    fn every_kind_fits_together() {
        for kind in KINDS {
            for (k, t, tool, big) in [(1.0, 0.0f64, 0.0f64, false), (0.8, 2.0, 0.0, true), (1.6, 5.0, 0.0, true), (1.3, 6.0, 6.0, false)] {
                let q = preset(kind);
                // der Kocher ist zu klein für 6 mm
                let (t, tool) = if kind == "stove" { (t.min(3.0), tool.min(2.0)) } else { (t, tool) };
                let o = Opts { w: q.w * k, d: q.d * k, h: q.h * k, t: if t > 0.0 { t } else { q.t }, tool, big, shapes: vec![flame()], ..q };
                let name = format!("{kind} {k} {t} {big}");
                let b = basket(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&b.pieces, o.t, 0.03), None, "{name}");
                for p in &b.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > (2.0 * o.t).min(6.0) - 0.1, "{name} {}: {th:?}", p.name);
                }
                assert!(b.holes > 0, "{name}");
                let n = b.pieces.iter().map(|p| p.at.len()).sum::<usize>();
                assert_eq!(n, match kind { "hex" => 7, "grill" => 6, _ => 5 }, "{name}");
            }
        }
    }
    /// von Hand: Sechseck 420 weit, Seite innen 420 / √3 = 242,49; Kreuzung bei (210 + 1,5) · tan 30° = 122,11 von der Mitte,
    /// Schlitz √3 · 3 = 5,196 breit; Wand = 2 · (122,11 + 2,598 + 30) = 309,42
    #[test]
    fn hexagon_by_hand() {
        let b = basket(&Opts { shapes: vec![], grips: false, ..preset("hex") }).unwrap();
        let s = span(&b.pieces[0].area);
        assert!((s[2] - s[0] - 309.42).abs() < 0.02, "{s:?}");
        // der Rost hängt nur in den drei Wänden, in die er hinausreicht
        let g = span(&b.pieces[2].area);
        assert!((g[1] + 213.0).abs() < 1e-6 && (g[3] - 209.0).abs() < 1e-6, "{g:?}");
        // der Topf steht: neben jeder Kerbe bleibt Rand
        let q = basket(&Opts { shapes: vec![], ..preset("stove") }).unwrap();
        let top = |m: &Multi, y: f64| m[0][0].windows(2).filter(|w| (w[0][1] - y).abs() < 1e-6 && (w[1][1] - y).abs() < 1e-6).map(|w| (w[0][0] - w[1][0]).abs()).sum::<f64>();
        assert!(top(&q.pieces[1].area, 190.0) > 50.0 && top(&q.pieces[2].area, 190.0) > 50.0);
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
