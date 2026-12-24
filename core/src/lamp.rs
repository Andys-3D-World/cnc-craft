//! LAMPE aus Platten: 3 bis 8 gleiche Wände mit Muster stehen im Vieleck um eine Mitte. Die Innenkanten der Wände berühren sich,
//! außen bleibt an jeder Ecke eine Kerbe – so braucht es keine schrägen Schnitte.
//! * Tischlampe: ein Boden steckt mit Zapfen in Schlitzen der Wände, darunter ist Platz für Fassung und Kabel; oben hält ein
//!   offener Ring mit Schlitzen die Wände zusammen.
//! * Hängelampe: dasselbe auf dem Kopf. Die Decke mit der Fassung trägt die Wände, unten sitzt der Ring.
use crate::boxgen::{Panel, Pt2};
use crate::boxpattern::{fill, tile};
use crate::flatkit::{area_of, circle, cut, rect, round_rect, slot, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub hang: bool,
    /// Zahl der Wände, Breite einer Wand innen, Höhe im Ganzen
    pub sides: usize,
    pub w: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    /// Muster: Kennungen der Formen; leer = ohne, `window` = ein großes Fenster je Wand
    pub shapes: Vec<&'static str>,
    pub window: bool,
    pub size: f64,
    pub web: f64,
    /// Loch für Fassung oder Kabel im Boden (0 = ohne), Lüftungslöcher darum
    pub hole: f64,
    pub vents: bool,
    /// Platz unter dem Boden (Tisch) oder über der Decke (Hängelampe)
    pub foot: f64,
    /// Überstand des Rings
    pub edge: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Lamp {
    pub pieces: Vec<Piece>,
    /// Durchmesser über die Ecken des Rings, freier Kreis innen
    pub wide: f64,
    pub inner: f64,
    /// Papier oder Folie hinter eine Wand: Breite, Höhe
    pub paper: XY,
    /// Löcher im Muster je Wand; passt das Loch der Fassung?
    pub holes: usize,
    pub hole_fits: bool,
}

/// regelmäßiges Vieleck, Abstand `r` von der Mitte zu den Seiten; eine Seite liegt vorn (y = −r)
fn polygon(n: usize, r: f64) -> Vec<XY> {
    let step = std::f64::consts::TAU / n as f64;
    let big = r / (step / 2.0).cos();
    (0..n).map(|i| -std::f64::consts::FRAC_PI_2 + (i as f64 - 0.5) * step).map(|a| [big * a.cos(), big * a.sin()]).collect()
}
fn turn(m: &Multi, a: f64) -> Multi {
    let (s, c) = a.sin_cos();
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] * c - q[1] * s, q[0] * s + q[1] * c]).collect()).collect()).collect()
}

pub fn lamp(o: &Opts) -> Result<Lamp, String> {
    let n = o.sides.clamp(3, 8);
    let (a, t, tool, h) = (o.w, o.t, o.tool, o.h);
    let step = std::f64::consts::TAU / n as f64;
    // Abstand der Innenseiten von der Mitte
    let r = a / (2.0 * (step / 2.0).tan());
    let bones = (tool > 0.0) as u8 as f64 * tool;
    let foot = o.foot.max(2.0 * t);
    let at = tabs(a, 60.0, t);
    let mut out = Lamp { hole_fits: true, ..Default::default() };

    // --- Boden oder Decke: Zapfen durch die Wände
    let floor = {
        let q = r - o.play / 2.0;
        let mut all: Vec<Multi> = vec![];
        for i in 0..n {
            let e = tenons([-a / 2.0, -q], [a / 2.0, -q], &at, t + o.play / 2.0);
            all.extend(e.iter().map(|m| turn(m, i as f64 * step)));
        }
        with_tenons(area_of(polygon(n, q)), &all, tool)?
    };
    let mut holes: Vec<Multi> = vec![];
    let rh = (o.hole / 2.0).max(if o.hole > 0.0 { tool / 2.0 } else { 0.0 });
    let rim = (2.0 * t).max(8.0);
    if rh > 0.0 {
        out.hole_fits = rh + rim <= r;
        if out.hole_fits {
            holes.push(area_of(circle([0.0, 0.0], rh)));
        }
    }
    if o.vents && out.hole_fits {
        // ein Kranz zwischen Fassung und Rand: so groß, wie der Platz es zulässt
        let (lo, hi) = (rh + rim * 0.7, r - rim);
        let d = (hi - lo).min(12.0);
        if d >= tool.max(5.0) {
            let ring = (lo + hi) / 2.0;
            let k = ((std::f64::consts::TAU * ring / (2.0 * d)) as usize).clamp(3, 24);
            holes.extend((0..k).map(|i| std::f64::consts::TAU * i as f64 / k as f64).map(|q| area_of(circle([ring * q.cos(), ring * q.sin()], d / 2.0))));
        }
    }
    let floor = plate(floor, &holes)?;

    // --- Wand: Schlitz für den Boden, am anderen Ende Zapfen in den Ring
    let slot_y = if o.hang { h - foot - t / 2.0 } else { foot + t / 2.0 };
    let (y0, y1) = if o.hang { (t, h) } else { (0.0, h - t) };
    let top = if o.hang { tenons([0.0, y0], [a, y0], &at, t) } else { tenons([a, y1], [0.0, y1], &at, t) };
    let wall = with_tenons(rect(0.0, y0, a, y1), &top, tool)?;
    let cuts = mortises([0.0, slot_y], false, &at, t, o.play, tool);
    let mut wall = plate(wall, &cuts)?;
    if !o.hang && foot > 14.0 {
        // Bogen zwischen zwei Füßen: Platz für das Kabel
        let leg = (a * 0.18).max(8.0);
        let high = foot - (1.5 * t).max(6.0);
        if a - 2.0 * leg > 12.0 && high > 5.0 {
            let k = (high * 0.9).min((a - 2.0 * leg) / 2.2);
            wall = cut(wall, &[area_of(round_rect(leg, -k * 2.0, a - leg, high, k))])?;
        }
    }
    // Feld für das Muster: vom Boden bis zum Ring
    let b = if o.hang { [y0, slot_y - t / 2.0 - bones] } else { [slot_y + t / 2.0 + bones, y1] };
    let mut open: Vec<Multi> = vec![];
    if o.window {
        let m = (2.0 * t).max(10.0);
        if a > 2.0 * m + 8.0 && b[1] - b[0] > 2.0 * m + 8.0 {
            open.push(area_of(round_rect(m, b[0] + m, a - m, b[1] - m, 5.0_f64.max(tool / 2.0 + 0.1))));
        }
    } else if !o.shapes.is_empty() {
        let field = Panel { name: "side".into(), w: a, h: b[1] - b[0], pts: [[0.0, b[0]], [a, b[0]], [a, b[1]], [0.0, b[1]]].iter().map(|q| Pt2 { x: q[0], y: q[1] }).collect(), holes: None, lines: None, at: None, wrap: None };
        let tiles: Vec<Vec<XY>> = o.shapes.iter().filter_map(|s| tile(s)).collect();
        open.extend(fill(&field, t, o.size, o.web, &tiles, None, false, None).into_iter().map(|r| {
            // der Fräser kommt nur in runde Ecken
            let p: Vec<XY> = r.iter().map(|q| [q.x, q.y]).collect();
            area_of(if tool > 0.0 { soften(&p, tool / 2.0, 0.0) } else { p })
        }));
    }
    out.holes = open.len();
    if !open.is_empty() {
        wall = plate(wall, &open)?;
    }
    let places = (0..n)
        .map(|i| {
            let (s, c) = (i as f64 * step).sin_cos();
            // nach außen: vorn (0, −1), dann reihum
            let (d, u) = ([s, -c], [c, s]);
            Place { o: [d[0] * r - u[0] * a / 2.0, d[1] * r - u[1] * a / 2.0, 0.0], u: [u[0], u[1], 0.0], v: [0.0, 0.0, 1.0] }
        })
        .collect();
    out.pieces.push(Piece::new("lampWall", wall, places));
    out.pieces.push(Piece::new(if o.hang { "lampTop" } else { "lampFloor" }, floor, vec![Place::flat([0.0, 0.0, slot_y - t / 2.0])]));

    // --- Ring: Schlitze für die Zapfen der Wände, Öffnung in der Mitte
    let outer = r + t + o.edge.max(1.5 * t).max(4.0);
    let gap = (r - (1.5 * t).max(5.0)).max(0.0);
    let p = o.play / 2.0;
    let mut ring_cuts: Vec<Multi> = vec![];
    for i in 0..n {
        for q in &at {
            let s = area_of(slot(q[0] - a / 2.0 - p, -r - t - p, q[1] - a / 2.0 + p, -r + p, tool, [true; 4]));
            ring_cuts.push(turn(&s, i as f64 * step));
        }
    }
    if gap > 8.0 {
        ring_cuts.push(area_of(soften(&polygon(n, gap), (gap * 0.12).max(tool / 2.0 + 0.1), 0.0)));
    }
    let ring = plate(area_of(soften(&polygon(n, outer), (t * 1.5).min(outer * 0.2), 0.0)), &ring_cuts)?;
    out.pieces.push(Piece::new("lampRing", ring, vec![Place::flat([0.0, 0.0, if o.hang { 0.0 } else { h - t }])]));
    out.wide = 2.0 * outer / (step / 2.0).cos();
    out.inner = 2.0 * r;
    out.paper = [(a - 1.0).max(0.0), (b[1] - b[0] - 1.0).max(0.0)];
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { hang: false, sides: 4, w: 100.0, h: 180.0, t: 3.0, play: 0.1, shapes: vec!["heart"], window: false, size: 14.0, web: 4.0, hole: 12.0, vents: true, foot: 28.0, edge: 6.0, tool: 0.0 }
    }
    #[test]
    fn every_lamp_holds_together() {
        let some = tile("heart").is_some();
        assert!(some);
        for hang in [false, true] {
            for sides in 3..=8 {
                for (w, h, t, tool) in [(60.0, 120.0, 3.0, 0.0), (100.0, 180.0, 4.0, 0.0), (120.0, 260.0, 6.0, 3.0), (45.0, 90.0, 3.0, 0.0)] {
                    for window in [false, true] {
                        let o = Opts { hang, sides, w, h, t, window, tool, hole: if hang { 40.0 } else { 0.0 }, ..defaults() };
                        let name = format!("{hang} {sides} {w} {t} {window}");
                        let l = lamp(&o).unwrap();
                        assert_eq!(l.pieces.iter().map(|p| p.at.len()).sum::<usize>(), sides + 2);
                        for p in &l.pieces {
                            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                            // Herzen haben oben eine Spitze aus Holz, die ist kein Steg: Wand mit Muster hier nicht messen
                            if window || p.name != "lampWall" {
                                let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                                assert!(th.0 > 2.0, "{name} {}: {th:?}", p.name);
                            }
                        }
                        assert_eq!(clash(&l.pieces, t, 0.03), None, "{name}");
                    }
                }
            }
        }
    }
    /// von Hand: Quadrat mit 100er Wänden, Material 3, Rand 6
    #[test]
    fn sizes_by_hand() {
        let l = lamp(&defaults()).unwrap();
        assert!((l.inner - 100.0).abs() < 1e-9);
        // Ring außen: 50 + 3 + 6 = 59 von der Mitte
        let s = span(&l.pieces[2].area);
        assert!((s[2] - 59.0).abs() < 1e-6 && (s[0] + 59.0).abs() < 1e-6, "{s:?}");
        // Wand: 0 bis 180, Boden bei 28 bis 31, darüber das Muster
        assert_eq!(span(&l.pieces[0].area).map(|v| v.round()), [0.0, 0.0, 100.0, 180.0]);
        assert_eq!(l.pieces[1].at[0].o[2], 28.0);
        assert!((l.paper[1] - (177.0 - 31.0 - 1.0)).abs() < 1e-9 && l.holes > 10);
        // Sechseck: innen 100 · √3
        let l = lamp(&Opts { sides: 6, ..defaults() }).unwrap();
        assert!((l.inner - 173.205).abs() < 0.001);
        // zu großes Loch wird weggelassen und gemeldet
        assert!(!lamp(&Opts { hole: 95.0, ..defaults() }).unwrap().hole_fits);
    }
}
