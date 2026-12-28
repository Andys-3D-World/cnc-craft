//! BLECHTEILE: Flansch, Grundplatte, Knotenblech, Öse, Winkel, Lasche und Scheibe aus wenigen Maßen. Dazu, wie viel Material
//! neben den Löchern stehen bleibt. Keine Festigkeits-Rechnung.
use crate::flatkit::{area_of, circle, closed, cut, round_rect, soften, XY};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const KINDS: [&str; 10] = ["flange", "plate", "slotted", "gusset", "lug", "angle", "tee", "cross", "strap", "washer"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Breite (Flansch, Scheibe: Außen-Ø) und Höhe
    pub w: f64,
    pub h: f64,
    pub t: f64,
    pub radius: f64,
    /// großes Loch in der Mitte (0 = keins)
    pub bore: f64,
    /// Schraubenlöcher: Anzahl, Ø, Lochkreis, Abstand der Mitte zum Rand
    pub n: usize,
    pub hole: f64,
    pub pc: f64,
    pub edge: f64,
    /// Breite der Schenkel (Winkel)
    pub leg: f64,
    /// Knotenblech: kurze Enden, freie Ecke für die Schweißnaht, Schräge nach innen gebogen
    pub tip: f64,
    pub free: f64,
    pub bow: bool,
    /// Langloch statt eines runden Lochs: so viel länger (Lasche)
    pub slot: f64,
}
#[derive(Default, Debug)]
pub struct Made {
    pub area: Multi,
    /// kleinster Abstand Loch–Rand oder Loch–Loch; negativ = sie überschneiden sich
    pub wall: Option<f64>,
}

fn slot(a: XY, b: XY, r: f64) -> Vec<XY> {
    if (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9 {
        return circle(a, r);
    }
    round_rect(a[0].min(b[0]) - r, a[1] - r, a[0].max(b[0]) + r, a[1] + r, r)
}
/// konvexe Hülle gegen den Uhrzeiger
fn hull(mut p: Vec<XY>) -> Vec<XY> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let half = |rev: bool| {
        let mut h: Vec<XY> = vec![];
        for i in 0..p.len() {
            let q = p[if rev { p.len() - 1 - i } else { i }];
            while h.len() > 1 && { let (a, b) = (h[h.len() - 2], h[h.len() - 1]); (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) <= 1e-12 } {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut a = half(false);
    a.extend(half(true));
    a
}
fn gap(a: &[XY], b: &[XY]) -> f64 {
    let seg = |q: &XY, r: &[XY]| (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); let d = [b[0] - a[0], b[1] - a[1]]; let l = d[0] * d[0] + d[1] * d[1]; let t = if l > 0.0 { (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 }; (q[0] - a[0] - t * d[0]).hypot(q[1] - a[1] - t * d[1]) }).fold(f64::MAX, f64::min);
    a.iter().map(|q| seg(q, b)).chain(b.iter().map(|q| seg(q, a))).fold(f64::MAX, f64::min)
}

pub fn part(o: &Opts) -> Result<Made, String> {
    let (w, h, r) = (o.w, o.h, o.hole / 2.0);
    let spread = |a: f64, b: f64, n: usize| (0..n).map(move |i| if n < 2 { (a + b) / 2.0 } else { a + (b - a) * i as f64 / (n - 1) as f64 });
    let mut holes: Vec<Vec<XY>> = vec![];
    let mut bore = |c: XY| if o.bore > 0.0 { holes.push(circle(c, o.bore / 2.0)) };
    let shape: Vec<XY> = match o.kind.as_str() {
        "flange" | "washer" => {
            bore([0.0; 2]);
            if o.kind == "flange" {
                holes.extend((0..o.n).map(|i| PI / 2.0 + 2.0 * PI * i as f64 / o.n as f64).map(|a| circle([o.pc / 2.0 * a.cos(), o.pc / 2.0 * a.sin()], r)));
            }
            circle([0.0; 2], w / 2.0)
        }
        "plate" => {
            bore([w / 2.0, h / 2.0]);
            let (e, n) = (o.edge, (o.n / 2).max(1));
            if o.n > 0 {
                // zwei Reihen oben und unten, bei 2 Löchern eine in der Mitte
                let rows: Vec<f64> = if o.n < 4 { vec![h / 2.0] } else { vec![e, h - e] };
                let per = if o.n < 4 { o.n } else { n };
                holes.extend(rows.into_iter().flat_map(|y| spread(e, w - e, per).map(move |x| [x, y])).map(|c| circle(c, r)));
            }
            round_rect(0.0, 0.0, w, h, o.radius)
        }
        "slotted" => {
            // Platte zum Einstellen: Langlöcher quer, bei 2 in der Mitte, bei 4 in zwei Reihen
            bore([w / 2.0, h / 2.0]);
            let e = o.edge;
            let long = o.slot.min(w / 2.0 - e - 2.0 * r).max(0.0);
            let rows: Vec<f64> = if o.n < 4 { vec![h / 2.0] } else { vec![e, h - e] };
            for y in rows.into_iter().filter(|_| o.n > 0) {
                holes.push(slot([e, y], [e + long, y], r));
                holes.push(slot([w - e - long, y], [w - e, y], r));
            }
            round_rect(0.0, 0.0, w, h, o.radius)
        }
        "tee" | "cross" => {
            // flacher Verbinder aus Schenkeln; `n` Löcher je Arm und eins in der Mitte (dort, wo sich die Schenkel treffen)
            let leg = o.leg.min(w * 0.8).min(h * 0.8);
            let (x0, x1) = ((w - leg) / 2.0, (w + leg) / 2.0);
            let (y0, y1) = if o.kind == "tee" { (h - leg, h) } else { ((h - leg) / 2.0, (h + leg) / 2.0) };
            let (ym, e) = ((y0 + y1) / 2.0, o.edge);
            let mut at: Vec<XY> = spread(e, x0 - e.min(x0 / 2.0), o.n).flat_map(|x| [[x, ym], [w - x, ym]]).collect();
            at.extend(spread(e, y0 - e.min(y0 / 2.0), o.n).map(|y| [w / 2.0, y]));
            if o.kind == "cross" {
                at.extend(spread(e, y0 - e.min(y0 / 2.0), o.n).map(|y| [w / 2.0, h - y]));
            }
            bore([w / 2.0, ym]);
            holes.extend(at.into_iter().map(|c| circle(c, r)));
            let p = if o.kind == "tee" {
                vec![[x0, 0.0], [x1, 0.0], [x1, y0], [w, y0], [w, h], [0.0, h], [0.0, y0], [x0, y0]]
            } else {
                vec![[x0, 0.0], [x1, 0.0], [x1, y0], [w, y0], [w, y1], [x1, y1], [x1, h], [x0, h], [x0, y1], [0.0, y1], [0.0, y0], [x0, y0]]
            };
            soften(&p, o.radius.min(leg / 2.5), o.radius)
        }
        "gusset" => {
            let tip = o.tip.min(w * 0.9).min(h * 0.9);
            let f = o.free.min(w - tip).min(h - tip).max(0.0);
            let mut p = if f > 0.0 { vec![[0.0, f], [f, 0.0]] } else { vec![[0.0, 0.0]] };
            p.extend([[w, 0.0], [w, tip]]);
            if o.bow {
                let n = 60;
                p.extend((1..n).map(|i| PI / 2.0 * (1.0 - i as f64 / n as f64)).map(|a| [w - (w - tip) * a.cos(), h - (h - tip) * a.sin()]));
            }
            p.extend([[tip, h], [0.0, h]]);
            // Loch dort, wo ringsum am meisten Platz ist: auf der Winkelhalbierenden
            let c = if o.bow { 0.27 } else { 0.31 };
            bore([w * c, h * c]);
            p
        }
        "lug" => {
            // Kreis um das Loch, tangential zum Fuß
            holes.push(circle([w / 2.0, h], r));
            let mut p = circle([w / 2.0, h], r + o.edge);
            p.extend([[0.0, 0.0], [w, 0.0]]);
            hull(p).into_iter().map(|q| [q[0], q[1].max(0.0)]).collect()
        }
        "angle" => {
            let leg = o.leg.min(w * 0.9).min(h * 0.9);
            let (a, e) = (leg / 2.0, o.edge);
            holes.extend(spread(leg + e, w - e, o.n).map(|x| [x, a]).chain(spread(leg + e, h - e, o.n).map(|y| [a, y])).map(|c| circle(c, r)));
            soften(&[[0.0, 0.0], [w, 0.0], [w, leg], [leg, leg], [leg, h], [0.0, h]], o.radius.min(leg / 2.5), o.radius)
        }
        _ => {
            // Lasche: links rundes Loch, rechts rund oder lang
            let (e, m) = (o.edge, h / 2.0);
            holes.push(circle([e, m], r));
            let s = o.slot.min(w - 2.0 * e - 2.0 * r).max(0.0);
            holes.push(slot([w - e - s, m], [w - e, m], r));
            round_rect(0.0, 0.0, w, h, o.radius)
        }
    };
    let shape: Vec<XY> = shape.into_iter().fold(vec![], |mut l, q| { if l.last() != Some(&q) { l.push(q) } l });
    // Löcher zum Rand und untereinander
    let inside = |q: &XY| crate::polyoffset::point_in_poly(q[0], q[1], &shape);
    let mut wall = holes.iter().map(|k| if k.iter().all(inside) { gap(k, &shape) } else { -gap(k, &shape) }).fold(f64::MAX, f64::min);
    for (i, a) in holes.iter().enumerate() {
        for b in &holes[i + 1..] {
            let over = a.iter().any(|q| crate::polyoffset::point_in_poly(q[0], q[1], b)) || b.iter().any(|q| crate::polyoffset::point_in_poly(q[0], q[1], a));
            wall = wall.min(if over { -gap(a, b) } else { gap(a, b) });
        }
    }
    let wall = (!holes.is_empty()).then_some(wall);
    // sauber getrennte Löcher brauchen keine Flächen-Rechnung: so bleiben alle Punkte, wie sie sind
    let area = if wall.is_none_or(|w| w > 1e-6) { vec![std::iter::once(shape).chain(holes).map(closed).collect()] } else { cut(area_of(shape), &holes.into_iter().map(area_of).collect::<Vec<_>>())? };
    Ok(Made { area, wall })
}
/// So viel Material sollte neben einem Loch bleiben (Faustregel)
pub fn least(o: &Opts) -> f64 {
    let d = if matches!(o.kind.as_str(), "washer" | "gusset") { 0.0 } else { o.hole };
    (o.t).max(d * 0.7)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, span};

    pub fn opts(kind: &str) -> Opts {
        Opts { kind: kind.into(), w: 120.0, h: 80.0, t: 4.0, radius: 8.0, bore: 40.0, n: 4, hole: 9.0, pc: 90.0, edge: 15.0, leg: 30.0, tip: 12.0, free: 12.0, bow: false, slot: 0.0 }
    }

    #[test]
    fn sizes_and_walls() {
        // Flansch: Lochkreis 90, Loch 9 → außen 60 − 45 − 4,5 = 10,5; innen 45 − 4,5 − 20 = 20,5
        let f = part(&opts("flange")).unwrap();
        assert_eq!((f.area.len(), f.area[0].len()), (1, 6));
        assert!((f.wall.unwrap() - 10.5).abs() < 0.03, "{:?}", f.wall);
        let want = PI * (3600.0 - 400.0 - 4.0 * 20.25);
        assert!((material(&f.area) - want).abs() < 5.0);
        // Grundplatte 120 × 80, Lochmitte 15 vom Rand
        let p = part(&opts("plate")).unwrap();
        assert!((p.wall.unwrap() - 10.5).abs() < 0.02 && p.area[0].len() == 6, "{:?}", p.wall);
        for (n, holes) in [(0, 0), (1, 1), (2, 2), (4, 4), (6, 6), (8, 8)] {
            assert_eq!(part(&Opts { n, bore: 0.0, ..opts("plate") }).unwrap().area[0].len(), holes + 1, "{n}");
        }
        // Öse: überall 15 mm um das Loch, Fuß 120 breit
        let l = part(&Opts { h: 50.0, ..opts("lug") }).unwrap();
        assert!((l.wall.unwrap() - 15.0).abs() < 0.03 && (span(&l.area)[3] - 69.5).abs() < 0.02, "{:?}", l.wall);
        // Langlöcher: 9 breit, 20 länger, Mitte 15 vom Rand → 10,5 oben und außen
        let s = part(&Opts { slot: 20.0, bore: 0.0, ..opts("slotted") }).unwrap();
        assert!(s.area[0].len() == 5 && (s.wall.unwrap() - 10.5).abs() < 0.02, "{:?}", s.wall);
        assert!((material(&s.area) - (9600.0 - (4.0 - PI) * 64.0 - 4.0 * (PI * 20.25 + 180.0))).abs() < 5.0);
        // T und Kreuz: Schenkel 30, zwei Löcher je Arm
        for (kind, holes, size) in [("tee", 6, 120.0 * 30.0 + 50.0 * 30.0), ("cross", 8, 120.0 * 30.0 + 50.0 * 30.0)] {
            let q = part(&Opts { n: 2, bore: 0.0, radius: 0.0, hole: 6.0, edge: 9.0, ..opts(kind) }).unwrap();
            assert_eq!((q.area.len(), q.area[0].len()), (1, holes + 1), "{kind}");
            assert!((material(&q.area) - (size - holes as f64 * PI * 9.0)).abs() < 3.0, "{kind} {}", material(&q.area));
            assert!(q.wall.unwrap() > 0.9, "{kind} {:?}", q.wall);
        }
        // Scheibe
        assert!((part(&opts("washer")).unwrap().wall.unwrap() - 40.0).abs() < 0.03);
    }

    #[test]
    fn gusset_leaves_the_weld_corner_free() {
        let g = part(&Opts { bore: 0.0, ..opts("gusset") }).unwrap();
        assert!(g.wall.is_none());
        // Rechteck 120 × 80 minus Schräge (108 × 68 / 2) minus Ecke (12 × 12 / 2)
        assert!((material(&g.area) - (9600.0 - 3672.0 - 72.0)).abs() < 1e-6);
        assert!(material(&part(&Opts { bow: true, bore: 0.0, ..opts("gusset") }).unwrap().area) < material(&g.area) - 500.0);
        // das Loch sitzt mitten im Material
        for bow in [false, true] {
            let k = part(&Opts { bore: 12.0, bow, w: 100.0, h: 100.0, ..opts("gusset") }).unwrap();
            assert!(k.wall.unwrap() > 7.0, "{bow} {:?}", k.wall);
        }
    }

    #[test]
    fn holes_that_do_not_fit_are_noticed() {
        assert!(part(&Opts { pc: 118.0, ..opts("flange") }).unwrap().wall.unwrap() < 0.0);
        assert!(part(&Opts { pc: 44.0, ..opts("flange") }).unwrap().wall.unwrap() < 0.0);
        for kind in KINDS {
            let p = part(&Opts { n: match kind { "angle" | "tee" => 2, "cross" => 1, _ => 4 }, bore: if matches!(kind, "tee" | "cross") { 0.0 } else { 40.0 }, ..opts(kind) }).unwrap();
            assert!(p.area.len() == 1 && p.wall.unwrap() >= 0.0, "{kind} {:?}", p.wall);
        }
        // Langloch in der Lasche
        let s = part(&Opts { slot: 20.0, h: 40.0, radius: 20.0, edge: 20.0, ..opts("strap") }).unwrap();
        assert!((s.wall.unwrap() - 15.5).abs() < 0.03, "{:?}", s.wall);
        assert!(least(&opts("flange")) > 6.0 && least(&opts("washer")) == 4.0);
    }
}
