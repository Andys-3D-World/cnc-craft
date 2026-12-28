//! PFLANZEN ZUM AUFHÄNGEN: `hang` = Ampel aus Platte, Ring und kleiner Scheibe an Schnüren, `wall` = Brett an der Wand mit einem Loch, in dem
//! der Topf hängt, von zwei Stützen getragen. Wie viel es trägt, wird nicht berechnet.
//! `hang`: Mitte bei x = y = 0, die Platte liegt bei z = 0. `wall`: x nach rechts (Mitte 0), y nach hinten, die Wand ist hinten.
use crate::flatkit::{area_of, circle, filleted, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::motifs::{gap, put};
use crate::polyclip::Multi;
use std::f64::consts::PI;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub wall: bool,
    /// wall: Löcher nebeneinander, Holz dazwischen, Streifen für einen Text über dem Brett (0 = ohne)
    pub n: usize,
    pub gap: f64,
    pub strip: f64,
    /// Durchmesser des Topfs (Loch: dort, wo er im Ring sitzt)
    pub pot: f64,
    /// Rand um das Loch
    pub rim: f64,
    /// hang: Abstand von Platte und Ring; wall: Höhe unter dem Brett
    pub h: f64,
    /// hang: Umriss von Platte und Ring in echter Größe; ein Kreis mit `pot`/2 + `rim` muss hineinpassen
    pub form: Vec<XY>,
    pub cords: usize,
    /// Loch für die Schnur
    pub cord: f64,
    /// wall: Schraubenloch, 0 = ohne; Form (Ø 1) in der Rückwand, leer = ohne (mehrere Ringe: eine Pfote); Durchmesser
    pub screw: f64,
    pub motif: Vec<Vec<XY>>,
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub size: V3,
    pub motif: f64,
    /// hang: Löcher für die Schnüre (Ring und Platte) und in der Scheibe oben
    pub cords: Vec<XY>,
    pub top: Vec<XY>,
    /// wall: Mitten der Löcher, Platz für den Text in der Rückwand (Teil 1)
    pub holes: Vec<XY>,
    pub text: [f64; 4],
}

/// kleinster Rand und kleinste Höhe
pub fn least(o: &Opts) -> XY {
    if o.wall { [(4.0 * o.t).max(16.0), 7.0 * o.t] } else { [(o.cord.max(o.tool) + 8.0).max(12.0), 2.0 * o.t] }
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let l = least(o);
    if o.rim < l[0] - 1e-9 || o.h < l[1] - 1e-9 || o.pot < 20.0 {
        return Err("small".into());
    }
    if o.wall { wall(o) } else { hang(o) }
}
fn hang(o: &Opts) -> Result<Made, String> {
    let r = o.pot / 2.0;
    let n = o.cords.clamp(3, 6);
    let s = o.cord.max(o.tool) / 2.0;
    let ring = if o.tool > 0.0 { soften(&o.form, 0.0, o.tool / 2.0) } else { o.form.clone() };
    let at: Vec<XY> = (0..n).map(|i| PI / 2.0 + 2.0 * PI * i as f64 / n as f64 + if n == 4 { PI / 4.0 } else { 0.0 }).map(|a| [(r + o.rim / 2.0) * a.cos(), (r + o.rim / 2.0) * a.sin()]).collect();
    let small = 0.3 * (r + o.rim).max(60.0);
    let ts = small - s - 5.0f64.max(0.8 * o.t);
    let top: Vec<XY> = at.iter().map(|q| { let l = q[0].hypot(q[1]); [q[0] / l * ts, q[1] / l * ts] }).collect();
    let holes = |c: &[XY]| -> Vec<Multi> { c.iter().map(|c| area_of(circle(*c, s))).collect() };
    let mut open = holes(&at);
    open.push(area_of(circle([0.0, 0.0], r)));
    let mut mid = holes(&top);
    mid.push(area_of(circle([0.0, 0.0], s)));
    let b = crate::motifs::bounds(&ring);
    // so hoch, dass die Schnüre schräg zur Mitte laufen
    let high = o.h + 1.1 * (r + o.rim);
    Ok(Made {
        pieces: vec![
            Piece::new("plhPlate", plate(area_of(ring.clone()), &holes(&at))?, vec![Place::flat([0.0; 3])]),
            Piece::new("plhRing", plate(area_of(ring), &open)?, vec![Place::flat([0.0, 0.0, o.h])]),
            Piece::new("plhTop", plate(area_of(circle([0.0, 0.0], small)), &mid)?, vec![Place::flat([0.0, 0.0, high])]),
        ],
        size: [b[2] - b[0], b[3] - b[1], high + o.t],
        motif: 0.0,
        cords: at,
        top,
        ..Default::default()
    })
}
fn wall(o: &Opts) -> Result<Made, String> {
    let (t, tool, r) = (o.t, o.tool, o.pot / 2.0);
    let n = o.n.max(1);
    let step = o.pot + o.gap;
    let w = o.pot + 2.0 * o.rim + (n - 1) as f64 * step;
    // Brett: vorn rund um das Loch, hinten gerade; hinten ist Platz für den Rand des Topfs
    let deep = r + o.rim + r + o.rim;
    let c = [0.0, r + o.rim];
    let bx = w / 2.0 - o.rim / 2.0;
    let at: Vec<XY> = (0..n).map(|i| [(i as f64 - (n - 1) as f64 / 2.0) * step, c[1]]).collect();
    let foot = (1.4 * t).max(8.0);
    let zb = foot + o.h;
    let above = (0.45 * o.pot).max(6.0 * t).max(o.size + 5.0 * t) + o.strip;
    let high = zb + t + above;
    // --- Brett (u = x, v = y)
    let mut ring: Vec<XY> = vec![[w / 2.0, c[1]], [w / 2.0, deep], [-w / 2.0, deep], [-w / 2.0, c[1]]];
    // ein Halbkreis, bei mehreren Löchern vorn links und rechts je ein Viertel
    let q = r + o.rim;
    ring.extend((1..64).map(|i| PI + PI * i as f64 / 64.0).map(|a| [(w / 2.0 - q) * a.cos().signum() + q * a.cos(), c[1] + q * a.sin()]));
    let back = tabs(w, 110.0, t);
    let arm = (0.72 * deep).max(5.0 * t).min(deep - 2.0 * t);
    let ta = tabs(arm, 110.0, t);
    let hb = o.h;
    let th = tabs(hb, 110.0, t);
    let mut holes: Vec<Multi> = at.iter().map(|c| area_of(circle(*c, r))).collect();
    for x in [-bx, bx] {
        holes.extend(mortises([x, deep - arm], true, &ta, t, o.play, tool));
    }
    let board = plate(with_tenons(area_of(ring), &tenons([w / 2.0, deep], [-w / 2.0, deep], &back, t), tool)?, &holes)?;
    // --- Rückwand (u = x + w/2, v = z)
    let e = (1.5 * t).max(8.0);
    let k = (0.35 * w).min(0.6 * above).min(0.35 * (o.pot + 2.0 * o.rim));
    let ring = filleted(&[([-e, 0.0], 8.0), ([w + e, 0.0], 8.0), ([w + e, high - k], 0.5 * k), ([w + e - 0.9 * k, high], 0.5 * k), ([0.9 * k - e, high], 0.5 * k), ([-e, high - k], 0.5 * k)]);
    let mut holes = mortises([0.0, zb + t / 2.0], false, &back, t, o.play, tool);
    for x in [-bx, bx] {
        holes.extend(mortises([w / 2.0 + x, zb - hb], true, &th, t, o.play, tool));
    }
    let mut out = Made { size: [w + 2.0 * e, deep + t, high], holes: at, text: [0.06 * w, zb + t + 5.0, 0.94 * w, zb + t + o.strip], ..Default::default() };
    let above = above - o.strip;
    let mid = [w / 2.0, zb + t + o.strip + 0.5 * above];
    let mut free = 0.0;
    if !o.motif.is_empty() {
        let s = o.size.min(above - 4.0 * t).min(0.5 * w);
        if s >= (2.0 * tool).max(15.0) {
            out.motif = s;
            free = s / 2.0;
            for m in &o.motif {
                let m = put(m, mid, s, 0.0);
                holes.push(area_of(if tool > 0.0 { soften(&m, tool / 2.0, 0.0) } else { m }));
            }
        }
    }
    if o.screw > 0.0 {
        // zwei oben neben dem Motiv, zwei unten in der Mitte zwischen den Stützen
        let q = o.screw.max(tool) / 2.0;
        let x = (0.3 * w).max(free + q + 1.5 * t).min(0.42 * w);
        for c in [[w / 2.0 - x, mid[1]], [w / 2.0 + x, mid[1]], [w / 2.0, zb - 0.5 * hb]] {
            let c = area_of(circle(c, q));
            if gap(&ring, [c[0][0][0][0], c[0][0][0][1]]) > 3.0 {
                holes.push(c);
            }
        }
    }
    let panel = plate(area_of(ring), &holes)?;
    // --- Stützen: u = y ab `deep − arm`, v = z ab `zb − hb`; innen ein Bogen
    let nose = (1.6 * t).max(10.0);
    let mut side: Vec<XY> = vec![[arm, 0.0], [arm, hb], [0.0, hb], [0.0, hb - nose]];
    side.extend((1..40).map(|i| PI / 2.0 * i as f64 / 40.0).map(|a| [(arm - nose) * (1.0 - a.cos()), (hb - nose) * (1.0 - a.sin())]));
    side.push([arm - nose, 0.0]);
    let mut q = tenons([arm, 0.0], [arm, hb], &th, t);
    q.extend(tenons([arm, hb], [0.0, hb], &ta.iter().rev().map(|q| [arm - q[1], arm - q[0]]).collect::<Vec<_>>(), t));
    let side = with_tenons(area_of(side), &q, tool)?;
    out.pieces = vec![
        Piece::new("plwBoard", board, vec![Place::flat([0.0, 0.0, zb])]),
        Piece::new("plwBack", panel, vec![Place::front([-w / 2.0, deep + t, 0.0])]),
        Piece::new("plwArm", side, [-bx, bx].iter().map(|x| Place::side([x - t / 2.0, deep - arm, zb - hb])).collect()),
    ];
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults(wall: bool) -> Opts {
        Opts { wall, n: 1, gap: 20.0, strip: 0.0, pot: 120.0, rim: 28.0, h: if wall { 90.0 } else { 80.0 }, form: circle([0.0; 2], 88.0), cords: 3, cord: 5.0, screw: 4.5, motif: vec![circle([0.0; 2], 0.5)], size: 30.0, t: 6.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn everything_that_hangs_fits_together() {
        for wall in [false, true] {
            for (pot, rim, h, t, tool, cords) in [(120.0, 28.0, 90.0, 6.0, 3.0, 3), (80.0, 16.0, 30.0, 4.0, 0.0, 4), (220.0, 80.0, 200.0, 18.0, 6.0, 6), (300.0, 30.0, 60.0, 4.0, 2.0, 5)] {
                let o = Opts { pot, rim, h, t, tool, cords, form: circle([0.0; 2], pot / 2.0 + rim), ..defaults(wall) };
                let name = format!("{wall} {pot} {rim} {t}");
                let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
                for p in &m.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 0.6 * t.min(6.0), "{name} {}: {th:?}", p.name);
                }
                assert!(wall || (m.cords.len() == cords && m.top.len() == cords));
            }
        }
    }
    /// von Hand: zwei Löcher mit 20 dazwischen machen das Brett 140 breiter; der Streifen für den Namen die Rückwand 30 höher
    #[test]
    fn two_holes_and_a_name() {
        let one = build(&defaults(true)).unwrap();
        for (t, tool) in [(6.0, 0.0), (12.0, 6.0)] {
            let o = Opts { n: 2, strip: 30.0, rim: if t > 6.0 { 50.0 } else { 28.0 }, t, tool, ..defaults(true) };
            let m = build(&o).unwrap();
            assert_eq!(clash(&m.pieces, t, 0.05), None);
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{}", p.name);
                assert!(thinnest(&p.area).unwrap_or((99.0, [0.0; 2])).0 > 3.0, "{}", p.name);
            }
            if t == 6.0 {
                assert_eq!(m.holes, [[-70.0, 88.0], [70.0, 88.0]]);
                assert!((m.size[0] - one.size[0] - 140.0).abs() < 1e-9 && (m.size[2] - one.size[2] - 30.0).abs() < 1e-9, "{:?}", m.size);
            }
        }
    }
    /// von Hand: Topf 120, Rand 28 → 176 breit, Löcher auf einem Kreis mit Radius 60 + 14
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults(false)).unwrap();
        assert!((m.size[0] - 176.0).abs() < 1e-6, "{:?}", m.size);
        assert!(m.cords.iter().all(|q| (q[0].hypot(q[1]) - 74.0).abs() < 1e-9));
        let m = build(&defaults(true)).unwrap();
        assert!((m.size[1] - 182.0).abs() < 1e-9 && m.motif == 30.0, "{:?} {}", m.size, m.motif);
        assert!(build(&Opts { rim: 10.0, ..defaults(true) }).is_err());
    }
}
