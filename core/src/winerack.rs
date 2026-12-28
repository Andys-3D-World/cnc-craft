//! WEINREGAL in vier Arten: `holes` = zwei Platten mit runden Löchern, dazwischen Bretter mit Zapfen; `grid` = Fächer aus Brettern, die mit
//! halben Schlitzen ineinander stecken; `cross` = Kiste mit zwei gekreuzten Brettern, darin liegen die Flaschen im Stapel; `wall` =
//! Wandregal, die Flaschen stehen in Löchern, darunter hängen Gläser an ihrem Fuß. Vorn ist y = 0, unten z = 0, links x = 0.
use crate::flatkit::{area_of, circle, rect, round_rect, slot, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 4] = ["holes", "grid", "cross", "wall"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub cols: usize,
    pub rows: usize,
    /// Durchmesser der Löcher oder Weite der Fächer
    pub hole: f64,
    /// Steg zwischen zwei Löchern
    pub web: f64,
    /// Abstand der beiden Platten oder Tiefe der Fächer
    pub deep: f64,
    pub t: f64,
    /// Löcher versetzt wie eine Bienenwabe
    pub comb: bool,
    /// Streifen oben für einen Text, 0 = keiner
    pub head: f64,
    /// Kreuz: Weite innen; Wandregal: Fuß der Gläser und Schraubenlöcher (0 = ohne)
    pub side: f64,
    pub foot: f64,
    pub screw: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub pieces: Vec<Piece>,
    pub bottles: usize,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    /// Feld für den Text auf dem ersten Teil
    pub text: Option<[f64; 4]>,
    /// Mitten der Flaschen: von vorn gesehen (Kreuz), von oben gesehen (Wandregal)
    pub at: Vec<XY>,
    /// Gläser am Wandregal und die Höhe, auf der die Flaschen stehen
    pub glasses: usize,
    pub stand: f64,
}

pub fn rack(o: &Opts) -> Result<Rack, String> {
    match o.kind.as_str() {
        "grid" => grid(o),
        "cross" => crossed(o),
        "wall" => wall(o),
        _ => holes(o),
    }
}
fn holes(o: &Opts) -> Result<Rack, String> {
    let (t, d, tool) = (o.t, o.hole, o.tool);
    let (cols, rows) = (o.cols.max(1), o.rows.max(1));
    // vom Rand: Steg, Brett, Steg, dann kommen die Löcher
    let e = (1.5 * t).max(9.0);
    let m = e + t + (1.2 * t).max(6.0);
    let p = d + o.web;
    let comb = o.comb && cols > 1;
    let step = if comb { p * 3f64.sqrt() / 2.0 } else { p };
    // unten ein Sockel mit Bogen: so steht das Regal auf zwei Füßen
    let foot = (2.0 * t).max(12.0);
    let w = 2.0 * m + cols as f64 * d + (cols - 1) as f64 * o.web;
    let body = foot + 2.0 * m + d + (rows - 1) as f64 * step;
    let h = body + o.head;
    let mut at: Vec<XY> = vec![];
    for j in 0..rows {
        let odd = comb && j % 2 == 1;
        for i in 0..cols - usize::from(odd) {
            at.push([m + d / 2.0 + i as f64 * p + if odd { p / 2.0 } else { 0.0 }, foot + m + d / 2.0 + j as f64 * step]);
        }
    }
    // Bretter: links und rechts stehend, unten und oben liegend dazwischen
    let (z0, z1) = (foot + e, body - e);
    let (tall, wide) = (z1 - z0, w - 2.0 * (e + t) - 2.0);
    let (up, across) = (tabs(tall, 110.0, t), tabs(wide, 110.0, t));
    let x0 = e + t + 1.0;
    let mut cuts: Vec<Multi> = at.iter().map(|c| area_of(circle(*c, d / 2.0))).collect();
    for x in [e + t / 2.0, w - e - t / 2.0] {
        cuts.extend(mortises([x, z0], true, &up, t, o.play, tool));
    }
    for z in [z0 + t / 2.0, z1 - t / 2.0] {
        cuts.extend(mortises([x0, z], false, &across, t, o.play, tool));
    }
    let leg = (0.14 * w).max(3.0 * t).min(0.3 * w);
    cuts.push(area_of(round_rect(leg, -foot, w - leg, foot * 0.6, foot * 0.6)));
    let face = plate(area_of(round_rect(0.0, 0.0, w, h, (0.06 * w).clamp(5.0, 25.0))), &cuts)?;
    // ein Brett `len` lang, Zapfen vorn und hinten; x = Tiefe, y = Länge
    let board = |len: f64, at: &[XY]| -> Result<Multi, String> {
        let back: Vec<XY> = at.iter().map(|q| [len - q[1], len - q[0]]).collect();
        let mut tn = tenons([o.deep, 0.0], [o.deep, len], at, t);
        tn.extend(tenons([0.0, len], [0.0, 0.0], &back, t));
        with_tenons(rect(0.0, 0.0, o.deep, len), &tn, tool)
    };
    let side = board(tall, &up)?;
    let shelf = board(wide, &across)?;
    // liegend: die Länge geht nach rechts, die Tiefe nach hinten
    let lie = |z: f64| Place { o: [x0, t, z + t], u: [0.0, 1.0, 0.0], v: [1.0, 0.0, 0.0] };
    Ok(Rack {
        pieces: vec![
            Piece::new("wineFace", face.clone(), vec![Place::front([0.0, t, 0.0])]),
            Piece::new("wineFace", face, vec![Place::front([0.0, 2.0 * t + o.deep, 0.0])]),
            Piece::new("wineSide", side, vec![Place::side([e, t, z0]), Place::side([w - e - t, t, z0])]),
            Piece::new("wineShelf", shelf, vec![lie(z0), lie(z1 - t)]),
        ],
        bottles: at.len(),
        size: [w, o.deep + 2.0 * t, h],
        text: (o.head >= 10.0).then(|| [m, body - 0.1 * o.head, w - m, h - 0.25 * o.head]),
        ..Default::default()
    })
}
fn grid(o: &Opts) -> Result<Rack, String> {
    let (t, c, d) = (o.t, o.hole, o.deep);
    let (cols, rows) = (o.cols.max(1), o.rows.max(1));
    // Überstand hinter der letzten Kreuzung
    let e = (2.0 * t).max(18.0);
    let len = |n: usize| n as f64 * c + (n + 1) as f64 * t + 2.0 * e;
    let mid = |i: usize| e + i as f64 * (c + t) + t / 2.0;
    let (w, h) = (len(cols), len(rows));
    let (s, half) = ((t + o.play) / 2.0, d / 2.0);
    // Brett: x = Tiefe, y = Länge; Schlitze von vorn (stehende) oder von hinten (liegende) bis zur Mitte
    let board = |l: f64, n: usize, front: bool| -> Result<Multi, String> {
        let cuts: Vec<Multi> = (0..=n)
            .map(|i| {
                let m = mid(i);
                area_of(if front { slot(-1.0, m - s, half + o.play / 2.0, m + s, o.tool, [false, true, true, false]) } else { slot(half - o.play / 2.0, m - s, d + 1.0, m + s, o.tool, [true, false, false, true]) })
            })
            .collect();
        plate(area_of(round_rect(0.0, 0.0, d, l, (0.5 * e).min(12.0))), &cuts)
    };
    Ok(Rack {
        pieces: vec![
            Piece::new("wineSide", board(h, rows, true)?, (0..=cols).map(|i| Place::side([mid(i) - t / 2.0, 0.0, 0.0])).collect()),
            Piece::new("wineShelf", board(w, cols, false)?, (0..=rows).map(|i| Place { o: [0.0, 0.0, mid(i) + t / 2.0], u: [0.0, 1.0, 0.0], v: [1.0, 0.0, 0.0] }).collect()),
        ],
        bottles: cols * rows,
        size: [w, d, h],
        ..Default::default()
    })
}

/// Flaschen mit Radius `r` in ein Fach aus geraden Wänden legen, eine nach der anderen an die tiefste freie Stelle. Wand = Punkt, Normale
/// nach innen (Länge 1); liefert die Mitten
fn pile(walls: &[(XY, XY)], r: f64) -> Vec<XY> {
    let mut out: Vec<XY> = vec![];
    let clear = |p: XY, out: &[XY]| walls.iter().all(|(a, n)| (p[0] - a[0]) * n[0] + (p[1] - a[1]) * n[1] >= r - 1e-6) && out.iter().all(|q| (p[0] - q[0]).hypot(p[1] - q[1]) >= 2.0 * r - 1e-6);
    while out.len() < 200 {
        let mut best: Option<XY> = None;
        let mut take = |p: XY, out: &[XY]| {
            if clear(p, out) && best.is_none_or(|b| p[1] < b[1] - 1e-6 || (p[1] < b[1] + 1e-6 && p[0] < b[0])) {
                best = Some(p);
            }
        };
        for (i, (a, n)) in walls.iter().enumerate() {
            // an zwei Wänden
            for (b, m) in &walls[i + 1..] {
                let det = n[0] * m[1] - n[1] * m[0];
                if det.abs() > 1e-9 {
                    let (c, d) = (r + a[0] * n[0] + a[1] * n[1], r + b[0] * m[0] + b[1] * m[1]);
                    take([(c * m[1] - d * n[1]) / det, (n[0] * d - m[0] * c) / det], &out);
                }
            }
            // an einer Wand und einer Flasche
            for q in &out {
                let k = r - ((q[0] - a[0]) * n[0] + (q[1] - a[1]) * n[1]);
                let l = 4.0 * r * r - k * k;
                if l >= 0.0 {
                    for e in [l.sqrt(), -l.sqrt()] {
                        take([q[0] + n[0] * k - n[1] * e, q[1] + n[1] * k + n[0] * e], &out);
                    }
                }
            }
        }
        for (i, q) in out.iter().enumerate() {
            for v in &out[i + 1..] {
                let (dx, dy) = (v[0] - q[0], v[1] - q[1]);
                let g = dx.hypot(dy);
                if g < 4.0 * r - 1e-9 {
                    let e = (4.0 * r * r - g * g / 4.0).sqrt() / g;
                    for e in [e, -e] {
                        take([(q[0] + v[0]) / 2.0 - dy * e, (q[1] + v[1]) / 2.0 + dx * e], &out);
                    }
                }
            }
        }
        match best {
            Some(p) => out.push(p),
            None => break,
        }
    }
    out
}
/// Kiste mit Kreuz: innen `side` × `side`, die beiden schrägen Bretter sind gleich und stecken mit halben Schlitzen ineinander
fn crossed(o: &Opts) -> Result<Rack, String> {
    let (t, a, d, tool) = (o.t, o.side, o.deep, o.tool);
    let e = (1.2 * t).max(8.0);
    let w = a + 2.0 * (t + e);
    let k = std::f64::consts::FRAC_1_SQRT_2;
    // die Kanten der geraden Enden berühren die Ecken der Kiste
    let long = a / k - t - o.play;
    if a < 2.0 * o.hole || d < 4.0 * t {
        return Err("small".into());
    }
    let at = tabs(d, 110.0, t);
    let (x0, x1) = (e, e + t + a);
    let slots: Vec<Multi> = [x0, x1].iter().flat_map(|x| mortises([x + t / 2.0, 0.0], true, &at, t, o.play, tool)).collect();
    let flat = plate(area_of(round_rect(0.0, 0.0, w, d, (0.8 * t).min(10.0))), &slots)?;
    // Seite: x nach hinten, y nach oben, Zapfen unten und oben
    let mut tn = tenons([0.0, 0.0], [d, 0.0], &at, t);
    tn.extend(tenons([d, a], [0.0, a], &at.iter().map(|q| [d - q[1], d - q[0]]).collect::<Vec<_>>(), t));
    let side = with_tenons(rect(0.0, 0.0, d, a), &tn, tool)?;
    let (s, m) = ((t + o.play) / 2.0, long / 2.0);
    let slash = plate(rect(0.0, 0.0, long, d), &[area_of(slot(m - s, -1.0, m + s, (d + o.play) / 2.0, tool, [false, false, true, true]))])?;
    let (cx, cz) = (x0 + t + a / 2.0, t + a / 2.0);
    let lean = |u: [f64; 3], v: f64, y: f64| {
        let p = Place { o: [0.0; 3], u, v: [0.0, v, 0.0] };
        let n = p.n();
        Place { o: [cx - u[0] * m - n[0] * t / 2.0, y, cz - u[2] * m - n[2] * t / 2.0], ..p }
    };
    // Fächer: unten, links, rechts, oben – je eine Wand der Kiste und zwei schräge Bretter
    let mid = [cx, cz];
    let off = |n: XY| ([mid[0] + n[0] * t / 2.0, mid[1] + n[1] * t / 2.0], n);
    let mut bottles = vec![];
    for walls in [
        [([cx, t], [0.0, 1.0]), off([k, -k]), off([-k, -k])],
        [([x0 + t, cz], [1.0, 0.0]), off([-k, k]), off([-k, -k])],
        [([x1, cz], [-1.0, 0.0]), off([k, k]), off([k, -k])],
        [([cx, t + a], [0.0, -1.0]), off([k, k]), off([-k, k])],
    ] {
        bottles.extend(pile(&walls, o.hole / 2.0));
    }
    Ok(Rack {
        pieces: vec![
            Piece::new("wineShelf", flat, vec![Place::flat([0.0; 3]), Place::flat([0.0, 0.0, t + a])]),
            Piece::new("wineSide", side, vec![Place::side([x0, 0.0, t]), Place::side([x1, 0.0, t])]),
            Piece::new("wineSlash", slash, vec![lean([k, 0.0, k], 1.0, 0.0), lean([k, 0.0, -k], -1.0, d)]),
        ],
        bottles: bottles.len(),
        size: [w, d, a + 2.0 * t],
        at: bottles,
        ..Default::default()
    })
}
/// Höhe für den Fuß eines Glases, Breite des Schlitzes für seinen Stiel
const FOOT_GAP: f64 = 16.0;
const STEM: f64 = 12.0;
/// Wandregal: `cols` Flaschen stehen auf einem Brett und stecken in Löchern darüber; ein drittes Brett trägt Gläser am Fuß
fn wall(o: &Opts) -> Result<Rack, String> {
    let (t, tool, hole) = (o.t, o.tool, o.hole);
    let (n, p) = (o.cols.max(1), hole + o.web);
    let inset = (1.2 * t).max(8.0);
    let wi = n as f64 * p + 0.4 * o.web;
    let deep = hole + 2.0 * o.web;
    let w = wi + 2.0 * (inset + t);
    // Unterkanten der drei Bretter, dann die Wangen, dann die Rückwand
    let z0 = 2.0 * inset + 5.0;
    let (zg, zs) = (z0 + inset, z0 + inset + t + FOOT_GAP);
    let zr = zs + t + 90.0;
    let z1 = zr + t + inset;
    let r = (o.screw / 2.0).max(tool / 2.0);
    let top = if o.screw > 0.0 { (4.0 * r + 12.0).max(24.0) } else { 14.0 };
    let h = z1 + o.head.max(top);
    if o.foot > deep || wi < o.foot || o.web < 4.0 {
        return Err("small".into());
    }
    let (up, dn) = (tabs(z1 - z0, 90.0, t), tabs(deep, 110.0, t));
    let across = tabs(wi, 130.0, t);
    let x0 = inset + t;
    // Wange: x nach hinten, die Wand ist bei x = deep; vorn oben und unten rund
    let ring = {
        let q = 0.35 * deep.min(z1 - z0);
        let arc = |c: XY, a0: f64| (0..=24).map(move |i| a0 + std::f64::consts::FRAC_PI_2 * i as f64 / 24.0).map(move |a| [c[0] + q * a.cos(), c[1] + q * a.sin()]);
        let mut v: Vec<XY> = arc([q, q + z0], std::f64::consts::PI).collect();
        v.extend([[deep, z0], [deep, z1]]);
        v.extend(arc([q, z1 - q], std::f64::consts::FRAC_PI_2));
        v
    };
    let mut slots: Vec<Multi> = vec![];
    for z in [zg, zs, zr] {
        slots.extend(mortises([0.0, z + t / 2.0], false, &dn, t, o.play, tool));
    }
    let cheek = plate(with_tenons(area_of(ring), &tenons([deep, z0], [deep, z1], &up, t), tool)?, &slots)?;
    // Brett: x nach rechts, y nach hinten; Zapfen links, rechts und hinten
    let board = |cuts: &[Multi]| -> Result<Multi, String> {
        let mut tn = tenons([wi, 0.0], [wi, deep], &dn, t);
        tn.extend(tenons([wi, deep], [0.0, deep], &across.iter().map(|q| [wi - q[1], wi - q[0]]).collect::<Vec<_>>(), t));
        tn.extend(tenons([0.0, deep], [0.0, 0.0], &dn.iter().map(|q| [deep - q[1], deep - q[0]]).collect::<Vec<_>>(), t));
        plate(with_tenons(rect(0.0, 0.0, wi, deep), &tn, tool)?, cuts)
    };
    let at: Vec<XY> = (0..n).map(|i| [wi / 2.0 + (i as f64 - (n - 1) as f64 / 2.0) * p, deep / 2.0]).collect();
    let rings: Vec<Multi> = at.iter().map(|c| area_of(circle(*c, hole / 2.0))).collect();
    let pitch = o.foot + 6.0;
    let k = (wi / pitch + 1e-9).floor() as usize;
    let stem = STEM.max(tool) / 2.0;
    let stems: Vec<Multi> = (0..k).map(|i| wi / 2.0 + (i as f64 - (k - 1) as f64 / 2.0) * pitch).map(|x| area_of(round_rect(x - stem, -3.0 * stem, x + stem, deep / 2.0 + stem, stem - 0.01))).collect();
    let mut cuts: Vec<Multi> = vec![];
    for x in [inset + t / 2.0, w - inset - t / 2.0] {
        cuts.extend(mortises([x, z0], true, &up, t, o.play, tool));
    }
    for z in [zg, zs, zr] {
        cuts.extend(mortises([x0, z + t / 2.0], false, &across, t, o.play, tool));
    }
    if o.screw > 0.0 {
        // oben in den Ecken; unten zwischen den Wangen, dort kommt man mit dem Schrauber heran
        let e = 2.0 * r + 6.0;
        cuts.extend([[e, h - e], [w - e, h - e], [x0 + e + t, z0 * 0.5], [w - x0 - e - t, z0 * 0.5]].map(|c| area_of(circle(c, r))));
    }
    let back = plate(area_of(round_rect(0.0, 0.0, w, h, (0.05 * w).clamp(5.0, 18.0))), &cuts)?;
    let lie = |z: f64| vec![Place::flat([x0, 0.0, z])];
    let e = 4.0 * r + 14.0;
    Ok(Rack {
        pieces: vec![
            Piece::new("wineBack", back, vec![Place::front([0.0, deep + t, 0.0])]),
            Piece::new("wineSide", cheek, vec![Place::side([inset, 0.0, 0.0]), Place::side([w - inset - t, 0.0, 0.0])]),
            Piece::new("wineRing", board(&rings)?, lie(zr)),
            Piece::new("wineShelf", board(&[])?, lie(zs)),
            Piece::new("wineGlass", board(&stems)?, lie(zg)),
        ],
        bottles: n,
        size: [w, deep + t, h],
        text: (o.head >= 10.0).then(|| [e, z1 + 0.18 * o.head, w - e, h - 0.2 * o.head]),
        at: at.iter().map(|q| [q[0] + x0, q[1]]).collect(),
        glasses: k,
        stand: zs + t,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { kind: "holes".into(), cols: 3, rows: 3, hole: 90.0, web: 14.0, deep: 160.0, t: 6.0, comb: false, head: 45.0, side: 360.0, foot: 80.0, screw: 5.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_rack_goes_together() {
        for kind in KINDS {
            // Kreuz und Wandregal haben keine Reihen; versetzt gibt es nur bei den Löchern
            for comb in [false, true] {
                for (cols, rows, hole, web, deep, t, tool, head) in [(3, 3, 90.0, 14.0, 160.0, 6.0, 0.0, 45.0), (1, 4, 85.0, 12.0, 120.0, 4.0, 0.0, 0.0), (5, 2, 100.0, 20.0, 200.0, 12.0, 6.0, 60.0), (2, 1, 90.0, 14.0, 180.0, 9.0, 4.0, 0.0)] {
                    let o = Opts { kind: kind.into(), comb, cols, rows, hole, web, deep, t, tool, head, ..defaults() };
                    let r = rack(&o).unwrap();
                    let name = format!("{kind} {comb} {cols} × {rows}");
                    assert_eq!(clash(&r.pieces, t, 0.03), None, "{name}");
                    match kind {
                        "cross" => assert!(r.bottles >= 4 && r.at.len() == r.bottles, "{name} {}", r.bottles),
                        "wall" => assert_eq!((r.bottles, r.at.len(), r.glasses > 0), (cols, cols, true), "{name}"),
                        _ => assert_eq!(r.bottles, cols * rows - if comb && kind == "holes" && cols > 1 { rows / 2 } else { 0 }, "{name}"),
                    }
                    for p in &r.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 5.5, "{name} {}: {th:?}", p.name);
                    }
                    if let Some(q) = r.text {
                        assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&r.pieces[0].area, q[k[0]], q[k[1]])) && q[3] - q[1] > 25.0, "{name}: {q:?}");
                    }
                }
            }
        }
    }
    /// von Hand: 6 mm, 3 × 3 Löcher Ø 90 mit Steg 14: Rand 9 + 6 + 7,2 = 22,2; breit 44,4 + 270 + 28 = 342,4
    /// Fächer: 3 · 90 + 4 · 6 + 2 · 18 = 330
    #[test]
    fn sizes_by_hand() {
        let r = rack(&defaults()).unwrap();
        assert!((r.size[0] - 342.4).abs() < 1e-9 && r.size[1] == 172.0 && (r.size[2] - (342.4 + 12.0 + 45.0)).abs() < 1e-9, "{:?}", r.size);
        let b = span(&r.pieces[0].area);
        assert!((b[2] - r.size[0]).abs() < 1e-6 && (b[3] - r.size[2]).abs() < 1e-6);
        let g = rack(&Opts { kind: "grid".into(), ..defaults() }).unwrap();
        assert_eq!((g.size, g.pieces[0].at.len(), g.pieces[1].at.len()), ([330.0, 160.0, 330.0], 4, 4));
        // jedes Fach ist genau so weit wie gewünscht
        assert_eq!(g.pieces[0].at[1].o[0] - g.pieces[0].at[0].o[0] - 6.0, 90.0);
    }
    /// Kreuz: 360 innen, 6 mm, Flasche 82. Von Hand unten: Mitte ab der Wandecke 82 / 2 · (1 + √2) + 3 · √2 = 103,2, also bis 256,8 zwei
    /// Flaschen nebeneinander; das schräge Brett ist 360 · √2 − 6 − 0,15 lang. Keine Flasche steckt in einem Brett oder einer anderen
    #[test]
    fn bottles_lie_in_the_cross() {
        let o = Opts { kind: "cross".into(), hole: 82.0, ..defaults() };
        let m = rack(&o).unwrap();
        let slash = m.pieces.iter().find(|p| p.name == "wineSlash").unwrap();
        assert!((span(&slash.area)[2] - (360.0 * 2f64.sqrt() - 6.15)).abs() < 1e-9);
        assert_eq!(m.at.iter().filter(|q| (q[1] - 47.0).abs() < 1e-6).count(), 2, "{:?}", m.at);
        let mid = [m.size[0] / 2.0, m.size[2] / 2.0];
        for (i, q) in m.at.iter().enumerate() {
            let d = [q[0] - mid[0], q[1] - mid[1]];
            assert!(d[0].abs() + 41.0 <= 180.0 + 1e-6 && d[1].abs() + 41.0 <= 180.0 + 1e-6);
            for s in [d[0] + d[1], d[0] - d[1]] {
                assert!(s.abs() / 2f64.sqrt() >= 44.0 - 1e-6, "{q:?}");
            }
            assert!(m.at[i + 1..].iter().all(|v| (v[0] - q[0]).hypot(v[1] - q[1]) >= 82.0 - 1e-5));
        }
    }
    /// Wandregal: 3 Flaschen, Loch 90, Steg 14: innen 3 · 104 + 5,6 = 317,6; Gläser mit Fuß 80 alle 86 mm: 3
    #[test]
    fn wall_rack_by_hand() {
        let m = rack(&Opts { kind: "wall".into(), ..defaults() }).unwrap();
        assert!((m.size[0] - (317.6 + 2.0 * 14.0)).abs() < 1e-9 && m.size[1] == 90.0 + 28.0 + 6.0 && m.glasses == 3, "{:?} {}", m.size, m.glasses);
        assert!(rack(&Opts { kind: "wall".into(), foot: 130.0, ..defaults() }).is_err());
        assert!(rack(&Opts { kind: "cross".into(), side: 150.0, ..defaults() }).is_err());
    }
}
