//! SCHABLONE ABFAHREN: Aus Punkten, die mit der Maschine angefahren wurden, wird ein Umriss.
//! Zwischen zwei Ecken liegt eine Gerade. Punkte auf einer Rundung verbindet eine Kurve, die auf einem Kreis genau ein
//! Kreisbogen ist; an einer Ecke hört die Rundung auf. Alles in mm.
use crate::shapes::Pt;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub p: Pt,
    /// auf einer Rundung (sonst Ecke)
    pub round: bool,
}

/// Näher liegende Punkte gelten als doppelt gedrückt
pub const SAME: f64 = 0.2;
/// So weit darf die gezeichnete Kurve höchstens neben der gerechneten liegen
const FINE: f64 = 0.01;

fn sub(a: Pt, b: Pt) -> Pt {
    Pt { x: a.x - b.x, y: a.y - b.y }
}
fn len(a: Pt) -> f64 {
    a.x.hypot(a.y)
}
fn unit(a: Pt) -> Pt {
    let l = len(a);
    if l > 0.0 { Pt { x: a.x / l, y: a.y / l } } else { Pt { x: 0.0, y: 0.0 } }
}

/// Richtung der Kurve im mittleren von drei Punkten: die des Kreises durch alle drei
fn through(a: Pt, b: Pt, c: Pt) -> Pt {
    let (u, v) = (sub(b, a), sub(c, b));
    let (lu, lv) = (len(u), len(v));
    let (u, v) = (unit(u), unit(v));
    let t = Pt { x: u.x * lv + v.x * lu, y: u.y * lv + v.y * lu };
    if len(t) < 1e-9 { u } else { unit(t) }
}
/// Richtung am anderen Ende, wenn das Stück ein Kreisbogen ist
fn mirrored(t: Pt, chord: Pt) -> Pt {
    let c = unit(chord);
    let d = 2.0 * (t.x * c.x + t.y * c.y);
    Pt { x: d * c.x - t.x, y: d * c.y - t.y }
}

/// Der Umriss als Linienzug (geschlossen: der erste Punkt steht nicht noch einmal am Ende)
pub fn outline(marks: &[Mark], closed: bool) -> Vec<Pt> {
    let n = marks.len();
    if n < 2 {
        return marks.iter().map(|m| m.p).collect();
    }
    let at = |i: isize| -> Option<Pt> {
        let k = if closed { i.rem_euclid(n as isize) } else { i };
        marks.get(usize::try_from(k).ok()?).map(|m| m.p)
    };
    // Rundung nur, wo es auf beiden Seiten einen Nachbarn gibt
    let dir: Vec<Option<Pt>> = (0..n as isize).map(|i| marks[i as usize].round.then(|| Some(through(at(i - 1)?, at(i)?, at(i + 1)?))).flatten().filter(|_| n > 2)).collect();
    let mut out = vec![marks[0].p];
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        let (a, b) = (marks[i].p, marks[j].p);
        let chord = sub(b, a);
        let d = len(chord);
        let ends = match (dir[i], dir[j]) {
            _ if d < 1e-9 => None,
            (None, None) => None,
            (Some(s), None) => Some((s, mirrored(s, chord))),
            (None, Some(e)) => Some((mirrored(e, chord), e)),
            (Some(s), Some(e)) => Some((s, e)),
        };
        if let Some((s, e)) = ends {
            let c = unit(chord);
            let turn = |t: Pt| (t.x * c.x + t.y * c.y).clamp(0.0, 1.0).acos();
            let (p, q) = (turn(s), turn(e));
            let pull = |f: f64| d / (f / 2.0).cos().powi(2);
            let (ms, me) = (pull(p), pull(q));
            let bend = p.max(q).max(1e-6);
            let r = d / (2.0 * bend.sin().max(0.05));
            let steps = ((p + q) / (8.0 * FINE / r).sqrt()).ceil().clamp(1.0, 200.0) as usize;
            for k in 1..steps {
                let t = k as f64 / steps as f64;
                let (t2, t3) = (t * t, t * t * t);
                let (h0, h1, h2, h3) = (2.0 * t3 - 3.0 * t2 + 1.0, t3 - 2.0 * t2 + t, 3.0 * t2 - 2.0 * t3, t3 - t2);
                out.push(Pt { x: h0 * a.x + h1 * ms * s.x + h2 * b.x + h3 * me * e.x, y: h0 * a.y + h1 * ms * s.y + h2 * b.y + h3 * me * e.y });
            }
        }
        if j != 0 {
            out.push(b);
        }
    }
    out
}

/// Der Kreis, der am besten durch die Punkte geht (ab drei): Mitte, Radius, größte Abweichung eines Punkts
pub fn circle(p: &[Pt]) -> Option<(Pt, f64, f64)> {
    if p.len() < 3 {
        return None;
    }
    let n = p.len() as f64;
    let m = Pt { x: p.iter().map(|q| q.x).sum::<f64>() / n, y: p.iter().map(|q| q.y).sum::<f64>() / n };
    let (mut xx, mut xy, mut yy, mut xz, mut yz) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for q in p {
        let (x, y) = (q.x - m.x, q.y - m.y);
        let z = x * x + y * y;
        (xx, xy, yy, xz, yz) = (xx + x * x, xy + x * y, yy + y * y, xz + x * z, yz + y * z);
    }
    let det = xx * yy - xy * xy;
    // fast auf einer Geraden
    if det <= 1e-6 * (xx + yy).powi(2) {
        return None;
    }
    let (a, b) = ((xz * yy - yz * xy) / det / 2.0, (yz * xx - xz * xy) / det / 2.0);
    let c = Pt { x: m.x + a, y: m.y + b };
    let r = (a * a + b * b + (xx + yy) / n).sqrt();
    let off = p.iter().map(|q| (len(sub(*q, c)) - r).abs()).fold(0.0, f64::max);
    Some((c, r, off))
}

fn cross(o: Pt, a: Pt, b: Pt) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}
/// Kreuzt sich der Umriss selbst?
pub fn crosses(p: &[Pt], closed: bool) -> bool {
    let n = p.len();
    let e = if closed { n } else { n.saturating_sub(1) };
    (0..e).any(|i| {
        let (a, b) = (p[i], p[(i + 1) % n]);
        (i + 2..e).filter(|&j| !(closed && i == 0 && j == n - 1)).any(|j| {
            let (c, d) = (p[j], p[(j + 1) % n]);
            cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0
        })
    })
}
/// Fläche in mm²
pub fn area(p: &[Pt]) -> f64 {
    (0..p.len()).map(|i| { let (a, b) = (p[i], p[(i + 1) % p.len()]); a.x * b.y - b.x * a.y }).sum::<f64>().abs() / 2.0
}
/// links, unten, Breite, Höhe
pub fn bounds(p: &[Pt]) -> [f64; 4] {
    let f = |g: fn(&Pt) -> f64| p.iter().map(g).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
    let ((x0, x1), (y0, y1)) = (f(|q| q.x), f(|q| q.y));
    [x0, y0, x1 - x0, y1 - y0]
}

/// Raster einer Platte ab (x, y): 1 = liegt nicht ganz im Umriss und gilt damit als verbraucht
pub fn outside_cells(p: &[Pt], x: f64, y: f64, cols: usize, rows: usize, cell: f64) -> Vec<u8> {
    let mut out = vec![0u8; cols * rows];
    let n = p.len();
    for r in 0..rows {
        // drei Zeilen je Zelle: unten, Mitte, oben; davon gilt nur, was überall innen liegt
        for f in [0.02, 0.5, 0.98] {
            let v = y + (r as f64 + f) * cell;
            let mut cuts: Vec<f64> = (0..n)
                .filter_map(|i| {
                    let (a, b) = (p[i], p[(i + 1) % n]);
                    ((a.y > v) != (b.y > v)).then(|| a.x + (v - a.y) / (b.y - a.y) * (b.x - a.x))
                })
                .collect();
            cuts.sort_by(f64::total_cmp);
            for c in 0..cols {
                let (l, h) = (x + (c as f64 + 0.02) * cell, x + (c as f64 + 0.98) * cell);
                if !cuts.chunks_exact(2).any(|s| s[0] <= l && h <= s[1]) {
                    out[r * cols + c] = 1;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(x: f64, y: f64, round: bool) -> Mark {
        Mark { p: Pt { x, y }, round }
    }
    fn on(r: f64, deg: f64) -> Pt {
        let (s, c) = deg.to_radians().sin_cos();
        Pt { x: 50.0 + r * c, y: 40.0 + r * s }
    }

    #[test]
    fn corners_stay_straight() {
        let q = [m(0.0, 0.0, false), m(100.0, 0.0, false), m(100.0, 50.0, false), m(0.0, 50.0, false)];
        assert_eq!(outline(&q, true), q.iter().map(|k| k.p).collect::<Vec<_>>());
        assert_eq!((outline(&q, false).len(), area(&outline(&q, true)), bounds(&outline(&q, true))), (4, 5000.0, [0.0, 0.0, 100.0, 50.0]));
        assert!(!crosses(&outline(&q, true), true));
        assert!(crosses(&[q[0].p, q[2].p, q[1].p, q[3].p], true));
    }

    /// vier ungleich verteilte Punkte auf einem Kreis: die Kurve ist der Kreis
    #[test]
    fn round_points_give_the_circle() {
        let q: Vec<Mark> = [0.0, 70.0, 170.0, 260.0].map(|d| Mark { p: on(60.0, d), round: true }).to_vec();
        let o = outline(&q, true);
        for p in &o {
            assert!(((p.x - 50.0).hypot(p.y - 40.0) - 60.0).abs() < 0.12, "{p:?}");
        }
        assert!(o.len() > 40 && !crosses(&o, true));
        // sechs Punkte: bis auf ein Hundertstel
        let q: Vec<Mark> = (0..6).map(|i| Mark { p: on(60.0, i as f64 * 60.0), round: true }).collect();
        assert!(outline(&q, true).iter().all(|p| ((p.x - 50.0).hypot(p.y - 40.0) - 60.0).abs() < 0.012));
    }

    /// Rechteck mit runder Seite: drei Ecken-Geraden bleiben gerade, der Bogen geht durch seinen Punkt
    #[test]
    fn a_curve_ends_at_a_corner() {
        let q = [m(0.0, 0.0, false), m(80.0, 0.0, false), m(100.0, 20.0, true), m(80.0, 40.0, false), m(0.0, 40.0, false)];
        let o = outline(&q, true);
        assert!(o.contains(&Pt { x: 100.0, y: 20.0 }));
        // ein Halbkreis um (80, 20)
        for p in o.iter().filter(|p| p.x > 80.0) {
            assert!(((p.x - 80.0).hypot(p.y - 20.0) - 20.0).abs() < 0.02, "{p:?}");
        }
        assert_eq!(o.iter().filter(|p| p.x < 79.0).count(), 2);
    }

    #[test]
    fn circle_from_points() {
        let (c, r, off) = circle(&[on(25.0, 10.0), on(25.0, 100.0), on(25.0, 250.0)]).unwrap();
        assert!((c.x - 50.0).abs() < 1e-9 && (c.y - 40.0).abs() < 1e-9 && (r - 25.0).abs() < 1e-9 && off < 1e-9);
        // ein Punkt einen Millimeter daneben fällt auf
        assert!(circle(&[on(25.0, 0.0), on(25.0, 90.0), on(26.0, 180.0), on(25.0, 270.0)]).unwrap().2 > 0.2);
        assert!(circle(&[on(1.0, 0.0), on(2.0, 0.0), on(3.0, 0.0)]).is_none() && circle(&[on(1.0, 0.0), on(2.0, 5.0)]).is_none());
    }

    #[test]
    fn cells_outside_count_as_used() {
        // Dreieck 10 × 10 im Raster 2 mm: nur Zellen, die ganz innen liegen, sind frei
        let t = [Pt { x: 5.0, y: 5.0 }, Pt { x: 15.0, y: 5.0 }, Pt { x: 5.0, y: 15.0 }];
        let u = outside_cells(&t, 5.0, 5.0, 5, 5, 2.0);
        let free: Vec<usize> = (0..5).map(|r| u[r * 5..r * 5 + 5].iter().filter(|c| **c == 0).count()).collect();
        assert_eq!(free, [4, 3, 2, 1, 0]);
    }
}
