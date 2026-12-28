//! PFLANZENSTÄNDER in drei Arten: `cross` = Platte auf einem Kreuzfuß, `hold` = Kreuzfuß mit Armen, zwischen denen der Topf steht,
//! `stairs` = Blumentreppe mit zwei Seiten. Die Kreuze stecken mit halben Schlitzen ineinander. Wie viel es trägt, wird nicht berechnet.
//! Mitte bei x = y = 0 (Treppe: links vorn bei 0), der Boden ist z = 0.
use crate::flatkit::{area_of, circle, rect, round_rect, slot, soften, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{put, widest};
use crate::polyclip::{run, Multi, Op};
use std::f64::consts::PI;

#[cfg(test)]
const KINDS: [&str; 3] = ["cross", "hold", "stairs"];
pub const SHAPES: [&str; 3] = ["round", "octagon", "square"];
/// weitere Umrisse aus contours.rs
pub const MORE: [&str; 11] = ["hexagon", "heart", "flower", "clover", "star", "sun", "leaf", "cloud", "egg", "apple", "cat"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Durchmesser von Topf oder Untersetzer
    pub pot: f64,
    /// so hoch steht der Topf (Treppe: die unterste Stufe)
    pub h: f64,
    pub shape: String,
    /// cross: aufgeleimter Rand; hold: Platte unter dem Topf
    pub ring: bool,
    /// hold: so hoch reichen die Arme über die Standfläche; stairs: Höhe je Stufe
    pub rise: f64,
    /// stairs: Stufen und Breite
    pub n: usize,
    pub w: f64,
    /// Form (Ø 1) in den Beinen, leer = ohne; Durchmesser
    pub motif: Vec<XY>,
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    /// Größe des Motivs, 0 = passt nicht oder keins
    pub motif: f64,
}

/// kleinste Höhe der Standfläche und kleinste Höhe der Arme oder Stufen
pub fn least_high(o: &Opts) -> XY {
    match o.kind.as_str() {
        "hold" => [bar_of(o) + o.t + if o.ring { o.t } else { 0.0 }, 2.0 * o.t],
        "stairs" => [4.0 * o.t, 2.0 * o.t],
        _ => [5.0 * o.t, 0.0],
    }
}
/// Höhe des Balkens, auf dem der Topf steht
fn bar_of(o: &Opts) -> f64 {
    (4.0 * o.t).max(0.14 * o.pot)
}
pub fn stand(o: &Opts) -> Result<Stand, String> {
    match o.kind.as_str() {
        "hold" => hold(o),
        "stairs" => stairs(o),
        _ => cross(o),
    }
}
/// Platte der Breite `s`
pub(crate) fn outline(shape: &str, s: f64) -> Vec<XY> {
    let r = s / 2.0;
    match shape {
        "octagon" => {
            let big = r / (PI / 8.0).cos();
            soften(&(0..8).map(|i| (i as f64 + 0.5) * PI / 4.0).map(|a| [big * a.cos(), big * a.sin()]).collect::<Vec<_>>(), 0.1 * r, 0.0)
        }
        "square" => round_rect(-r, -r, r, r, 0.15 * r),
        // der Kreis für den Topf passt immer hinein, die Form ragt darüber hinaus
        id => crate::contours::around(id, r).unwrap_or_else(|| circle([0.0, 0.0], r)),
    }
}
/// halbe Schlitze in zwei gleiche Platten, die sich bei x = 0 kreuzen: die erste von unten, die zweite von oben
fn halves(body: &Multi, z0: f64, z1: f64, top: f64, o: &Opts) -> Result<[Multi; 2], String> {
    let (s, mid) = ((o.t + o.play) / 2.0, (z0 + z1) / 2.0);
    Ok([
        plate(body.clone(), &[area_of(slot(-s, -5.0, s, mid + o.play / 2.0, o.tool, [false, false, true, true]))])?,
        plate(body.clone(), &[area_of(slot(-s, mid - o.play / 2.0, s, top + 5.0, o.tool, [true, true, false, false]))])?,
    ])
}
fn standing(t: f64) -> [Place; 2] {
    [Place::front([0.0, t / 2.0, 0.0]), Place::side([-t / 2.0, 0.0, 0.0])]
}
/// die Form an die breiteste Stelle eines Rings, mit `wall` Holz ringsum; None = zu klein
fn inlay(ring: &[XY], o: &Opts, wall: f64) -> Option<(Vec<XY>, f64)> {
    let (c, r) = widest(ring);
    let s = o.size.min(2.0 * (r - wall));
    if o.motif.len() < 3 || s < (2.0 * o.tool).max(12.0) {
        return None;
    }
    let m = put(&o.motif, c, s, 0.0);
    Some((if o.tool > 0.0 { soften(&m, o.tool / 2.0, 0.0) } else { m }, s))
}
fn cross(o: &Opts) -> Result<Stand, String> {
    let t = o.t;
    let rim = (2.0 * t).max(12.0);
    // Platz zum Hineinstellen: 2 mm ringsum
    let d = o.pot + 4.0 + 2.0 * rim;
    let hi = (o.h - t).max(4.0 * t);
    let (foot, top) = (d / 2.0, 0.42 * d);
    // Bein: rechte Seite von unten nach oben, in der Mitte schmaler
    let deep = (0.1 * d).min(0.12 * hi);
    let lift = (0.05 * hi).min(10.0);
    let mut e: Vec<XY> = vec![[foot, 0.0], [foot - 0.2 * lift, lift]];
    e.extend((1..=40).map(|i| i as f64 / 40.0).map(|u| [foot - 0.2 * lift + (top - foot + 0.2 * lift) * u - deep * (PI * u).sin(), lift + (hi - lift) * u]));
    let ring: Vec<XY> = e.iter().copied().chain(e.iter().rev().map(|q| [-q[0], q[1]])).collect();
    // Bogen zwischen den Füßen; in der Mitte bleiben für die Kreuzung mindestens 4 Dicken stehen
    let leg = (0.13 * d).max(2.0 * t);
    let arc = (0.55 * hi).min(hi - 4.0 * t);
    let mut cuts: Vec<Multi> = vec![];
    let z0 = if arc > 3.0 {
        let a = foot - leg;
        cuts.push(area_of(round_rect(-a, -2.0 * hi, a, arc, (0.95 * a).min(arc))));
        arc
    } else {
        0.0
    };
    let body = plate(area_of(ring), &cuts)?;
    let mut out = Stand { size: [d, d, o.h.max(hi + t) + if o.ring { t } else { 0.0 }], ..Default::default() };
    // Motiv in jeder Hälfte: der Teil neben der Kreuzung
    let half = run(Op::Intersection, &[body.clone(), rect(t / 2.0, -1.0, d, hi + 1.0)])?;
    let mut holes: Vec<Multi> = vec![];
    if let Some((m, s)) = half.first().and_then(|p| p.first()).and_then(|r| inlay(&r[..r.len() - 1], o, (1.2 * t).max(5.0))) {
        out.motif = s;
        holes.push(area_of(m.iter().map(|q| [-q[0], q[1]]).collect()));
        holes.push(area_of(m));
    }
    let body = plate(body, &holes)?;
    let [a, b] = halves(&body, z0, hi, hi, o)?;
    // je Hälfte ein Zapfen durch die Platte
    let (m, w) = (0.55 * top, (0.3 * top).max(1.5 * t));
    let at = [[top - m - w / 2.0, top - m + w / 2.0], [top + m - w / 2.0, top + m + w / 2.0]];
    let tn = tenons([top, hi], [-top, hi], &at, t);
    let (a, b) = (with_tenons(a, &tn, o.tool)?, with_tenons(b, &tn, o.tool)?);
    let mut slots = mortises([-top, 0.0], false, &at, t, o.play, o.tool);
    slots.extend(mortises([0.0, -top], true, &at, t, o.play, o.tool));
    let base = area_of(outline(&o.shape, d));
    if !SHAPES.contains(&o.shape.as_str()) {
        let b = crate::flatkit::span(&base);
        (out.size[0], out.size[1]) = (b[2] - b[0], b[3] - b[1]);
    }
    let [pa, pb] = standing(t);
    out.pieces = vec![Piece::new("plantLeg", a, vec![pa]), Piece::new("plantLeg", b, vec![pb]), Piece::new("plantTop", plate(base.clone(), &slots)?, vec![Place::flat([0.0, 0.0, hi])])];
    if o.ring {
        out.pieces.push(Piece::new("plantRing", plate(base, &[area_of(circle([0.0, 0.0], o.pot / 2.0 + 2.0))])?, vec![Place::flat([0.0, 0.0, hi + t])]));
    }
    Ok(out)
}
fn hold(o: &Opts) -> Result<Stand, String> {
    let t = o.t;
    // innere Ecken rund: dort würde es sonst reißen. So weit steht der Topf von den Armen weg
    let r = (o.tool / 2.0).max(3.0);
    let half = o.pot / 2.0 + r + 0.5;
    let arm = (2.2 * t).max(0.09 * o.pot);
    let bar = bar_of(o);
    // Oberkante des Kreuzes; mit Platte steht der Topf eine Dicke höher
    let z = (o.h - if o.ring { t } else { 0.0 }).max(bar + t);
    let tall = z + if o.ring { t } else { 0.0 } + o.rise.max(t);
    let f = half + arm;
    let ring = vec![[-f, 0.0], [-half, 0.0], [-half, z - bar], [half, z - bar], [half, 0.0], [f, 0.0], [f, tall], [half, tall], [half, z], [-half, z], [-half, tall], [-f, tall]];
    let body = soften(&ring, (0.3 * arm).min(8.0), r);
    // unten bleiben die Füße gerade
    let body = union(area_of(body), &[rect(-f, 0.0, -half, 0.4 * arm), rect(half, 0.0, f, 0.4 * arm)])?;
    let [a, b] = halves(&body, z - bar, z, z, o)?;
    let (a, b) = (with_tenons(a, &[], 0.0)?, with_tenons(b, &[], 0.0)?);
    let [pa, pb] = standing(t);
    let mut out = Stand { size: [2.0 * f, 2.0 * f, tall], ..Default::default() };
    out.pieces = vec![Piece::new("plantLeg", a, vec![pa]), Piece::new("plantLeg", b, vec![pb])];
    if o.ring {
        out.pieces.push(Piece::new("plantTop", area_of(circle([0.0, 0.0], o.pot / 2.0)), vec![Place::flat([0.0, 0.0, z])]));
    }
    Ok(out)
}
fn stairs(o: &Opts) -> Result<Stand, String> {
    let (t, tool, n) = (o.t, o.tool, o.n.clamp(2, 6));
    let wide = (o.w - 2.0 * t).max(4.0 * t);
    let step = o.pot + 10.0;
    // vor jeder Stufe steht noch etwas Holz, die Seiten ragen als Kante über die Bretter
    let (nose, edge) = (0.8 * t, (1.2 * t).max(6.0));
    let depth = 2.0 * nose + n as f64 * step;
    let top = |j: usize| o.h.max(4.0 * t) + j as f64 * o.rise;
    let y = |j: usize| nose + j as f64 * step;
    let mut e: Vec<XY> = vec![[0.0, 0.0], [depth, 0.0], [depth, top(n - 1) + edge]];
    for j in (1..n).rev() {
        e.extend([[y(j) - nose, top(j) + edge], [y(j) - nose, top(j - 1) + edge]]);
    }
    e.push([0.0, top(0) + edge]);
    let r = (0.3 * o.rise).min(0.06 * step + 3.0);
    let round = soften(&e, r, (tool / 2.0).max(2.0));
    // unten gerade stehen lassen
    let body = union(area_of(round), &[rect(0.0, 0.0, r + 1.0, r + 1.0), rect(depth - r - 1.0, 0.0, depth, r + 1.0)])?;
    // Bretter und unter jedem vorn eine Leiste
    let rail = (0.6 * (top(0) - t)).clamp(2.0 * t, 45.0f64.max(3.0 * t));
    let (bt, rt) = (tabs(step, 90.0, t), tabs(rail, rail, t.min(rail / 6.0)));
    let turn = |at: &[XY], l: f64| -> Vec<XY> { at.iter().map(|q| [l - q[1], l - q[0]]).collect() };
    let mut cuts: Vec<Multi> = vec![];
    for j in 0..n {
        cuts.extend(mortises([y(j), top(j) - t / 2.0], false, &bt, t, o.play, tool));
        cuts.extend(mortises([y(j) + 1.5 * t, top(j) - t - rail], true, &rt, t, o.play, tool));
    }
    let leg = (0.14 * depth).max(2.5 * t);
    let arc = (0.5 * (top(0) - t)).min(0.25 * depth);
    // vorn darf der Bogen nicht in das Zapfenloch der Leiste laufen
    let x0 = leg.max(y(0) + 3.5 * t);
    if arc > 6.0 && depth - leg - x0 > 2.0 * arc {
        cuts.push(area_of(round_rect(x0, -arc, depth - leg, arc, arc * 0.98)));
    }
    let mut out = Stand { size: [wide + 2.0 * t, depth, top(n - 1) + edge], ..Default::default() };
    // Motive unter den Stufen, die Platz haben
    let wall = (1.2 * t).max(5.0);
    for j in 0..n {
        let (a, b) = (y(j) + 2.0 * t + wall, if j + 1 == n { depth } else { y(j + 1) + t });
        let zone = [[a - wall, arc.max(0.0)], [b, arc.max(0.0)], [b, top(j) - t], [a - wall, top(j) - t]];
        if let Some((m, s)) = inlay(&zone, o, wall) {
            out.motif = out.motif.max(s);
            cuts.push(area_of(m));
        }
    }
    let side = plate(body, &cuts)?;
    let mut tn = tenons([wide, 0.0], [wide, step], &bt, t);
    tn.extend(tenons([0.0, step], [0.0, 0.0], &turn(&bt, step), t));
    let board = with_tenons(rect(0.0, 0.0, wide, step), &tn, tool)?;
    let mut tn = tenons([wide, 0.0], [wide, rail], &rt, t);
    tn.extend(tenons([0.0, rail], [0.0, 0.0], &turn(&rt, rail), t));
    let bar = with_tenons(rect(0.0, 0.0, wide, rail), &tn, tool)?;
    out.pieces = vec![
        Piece::new("plantSide", side, vec![Place::side([0.0; 3]), Place::side([wide + t, 0.0, 0.0])]),
        Piece::new("plantStep", board, (0..n).map(|j| Place::flat([t, y(j), top(j) - t])).collect()),
        Piece::new("plantRail", bar, (0..n).map(|j| Place::front([t, y(j) + 2.0 * t, top(j) - t - rail])).collect()),
    ];
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { kind: "cross".into(), pot: 160.0, h: 200.0, shape: "round".into(), ring: true, rise: 60.0, n: 3, w: 400.0, motif: circle([0.0, 0.0], 0.5), size: 40.0, t: 6.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_stand_goes_together() {
        for kind in KINDS {
            for shape in SHAPES {
                for (pot, h, rise, n, w, t, tool, ring) in [(160.0, 200.0, 60.0, 3, 400.0, 6.0, 0.0, true), (90.0, 60.0, 40.0, 2, 250.0, 4.0, 0.0, false), (300.0, 400.0, 150.0, 4, 800.0, 18.0, 6.0, true), (220.0, 120.0, 100.0, 5, 600.0, 12.0, 4.0, true)] {
                    let o = Opts { kind: kind.into(), shape: shape.into(), pot, h, rise, n, w, t, tool, ring, ..defaults() };
                    let s = stand(&o).unwrap();
                    let name = format!("{kind} {shape} {pot} {t}");
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 0.7 * t, "{name} {}: {th:?}", p.name);
                    }
                    // steht auf dem Boden, und der Topf passt hinein
                    assert!(span(&s.pieces[0].area)[1].abs() < 1e-6, "{name}: {:?}", span(&s.pieces[0].area));
                    assert!(s.motif > 0.0 || kind == "hold" || h < 100.0, "{name}: {}", s.motif);
                }
            }
        }
    }
    /// kleinste Höhen und ein Topf, der gerade noch zum Material passt
    #[test]
    fn the_least_heights_still_work() {
        for kind in KINDS {
            for (pot, t, tool, ring) in [(48.0, 6.0, 0.0, true), (144.0, 18.0, 8.0, false), (300.0, 12.0, 6.0, true)] {
                let o = Opts { kind: kind.into(), pot, t, tool, ring, w: 200.0, ..defaults() };
                let [h, rise] = least_high(&o);
                let s = stand(&Opts { h, rise, ..o.clone() }).unwrap();
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{kind} {pot}");
                assert!(s.pieces.iter().all(|p| p.area.len() == 1), "{kind} {pot}");
            }
        }
    }
    /// von Hand: Platte 160 + 4 + 2 · 12 = 188; Standfläche genau auf der gewünschten Höhe; Arme innen 160 + 7 = 167 weit
    #[test]
    fn sizes_by_hand() {
        let s = stand(&defaults()).unwrap();
        assert_eq!(s.size, [188.0, 188.0, 206.0]);
        assert_eq!(s.pieces[2].at[0].o[2] + 6.0, 200.0);
        let r = &s.pieces[3].area[0];
        assert!((span(&vec![vec![r[1].clone()]])[2] - 82.0).abs() < 1e-6);
        let k = stand(&Opts { kind: "hold".into(), ..defaults() }).unwrap();
        assert_eq!(k.size, [167.0 + 2.0 * 14.4, 167.0 + 2.0 * 14.4, 260.0]);
        assert_eq!(k.pieces[2].at[0].o[2] + 6.0, 200.0);
        // Treppe: 3 · 170 + 2 · 4,8 tief, oberste Kante 200 + 120 + 7,2
        let t = stand(&Opts { kind: "stairs".into(), ..defaults() }).unwrap();
        assert!((t.size[1] - 519.6).abs() < 1e-9 && (t.size[2] - 327.2).abs() < 1e-9, "{:?}", t.size);
        assert_eq!(t.pieces[1].at.iter().map(|p| p.o[2] + 6.0).collect::<Vec<_>>(), [200.0, 260.0, 320.0]);
    }
    #[test]
    fn a_pot_fits_on_every_other_shape_too() {
        for shape in MORE {
            for (pot, h, t, tool) in [(160.0, 200.0, 6.0, 0.0), (220.0, 260.0, 12.0, 6.0)] {
                let o = Opts { shape: shape.into(), pot, h, t, tool, ..defaults() };
                let s = stand(&o).unwrap();
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{shape}");
                for p in &s.pieces {
                    assert_eq!(p.area.len(), 1, "{shape} {}", p.name);
                    assert!(thinnest(&p.area).map_or(99.0, |v| v.0) > 0.7 * t, "{shape} {}: {:?}", p.name, thinnest(&p.area));
                }
                // the round plate would fit into it, and the size named is the real one
                let ring = &s.pieces[2].area[0][0];
                assert!(crate::motifs::gap(&ring[..ring.len() - 1], [0.0; 2]) > (pot + 4.0) / 2.0 + 2.0 * t - 0.01, "{shape}");
                let b = span(&s.pieces[2].area);
                assert!((b[2] - b[0] - s.size[0]).abs() < 0.01 && (b[3] - b[1] - s.size[1]).abs() < 0.01, "{shape}");
            }
        }
    }
}
