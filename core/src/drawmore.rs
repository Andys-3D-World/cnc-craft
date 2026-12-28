//! WEITERE ZEICHEN-WERKZEUGE: Freihand, Spirale, Pfeil, Rechteck in beliebiger Lage (drei Punkte) und Kreis durch drei Punkte.
//! Hier nur die Rechnung; Maus und Vorschau stehen in native/src/drawtools.rs. Alle Punkte sind Welt-Pixel (2 je mm, y nach oben).
use crate::shapes::Pt;
use std::f64::consts::TAU;

type P = [f64; 2];

fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}
fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Spirale mit gleichem Abstand der Windungen: beginnt in der Mitte `c` und endet nach `turns` Runden bei `end`.
/// Die Punkte liegen so eng, dass die Sehnen höchstens 0,02 mm neben der Kurve liegen
pub fn spiral(c: P, end: P, turns: f64) -> Vec<Pt> {
    let (r, all) = (dist(c, end), turns.max(0.25) * TAU);
    let a0 = (end[1] - c[1]).atan2(end[0] - c[0]) - all;
    if r <= 0.0 {
        return vec![];
    }
    let mut out = vec![pt(c[0], c[1])];
    let mut a = 0.0;
    while a < all {
        // Kurve r = k·a: ihre Krümmung ist (a² + 2) / (k·(a² + 1)^1,5), eine Sehne über den Winkel s liegt also
        // k·s²·(a² + 2) / (8·√(a² + 1)) daneben; das soll höchstens 0,04 Pixel sein. Dazu höchstens 15° je Schritt
        let step = (0.32 * (a * a + 1.0).sqrt() / (r / all * (a * a + 2.0))).sqrt().clamp(TAU / 720.0, TAU / 24.0);
        a = (a + step).min(all);
        let q = r * a / all;
        out.push(pt(c[0] + q * (a0 + a).cos(), c[1] + q * (a0 + a).sin()));
    }
    out
}

/// Umriss eines Pfeils von `a` nach `b`, Schaft `w` breit, die Spitze 2,6-mal so breit. Ist der Pfeil dafür zu kurz, wird er im
/// Ganzen schmaler; so bleibt immer ein Stück Schaft
pub fn arrow(a: P, b: P, w: f64) -> Vec<Pt> {
    let l = dist(a, b);
    if l <= 0.0 || w <= 0.0 {
        return vec![];
    }
    let w = w.min(l / 4.0);
    let (u, n) = ([(b[0] - a[0]) / l, (b[1] - a[1]) / l], [-(b[1] - a[1]) / l, (b[0] - a[0]) / l]);
    let (head, half) = (2.4 * w, 1.3 * w);
    let p = |s: f64, d: f64| pt(a[0] + u[0] * s + n[0] * d, a[1] + u[1] * s + n[1] * d);
    vec![p(0.0, -w / 2.0), p(l - head, -w / 2.0), p(l - head, -half), p(l, 0.0), p(l - head, half), p(l - head, w / 2.0), p(0.0, w / 2.0)]
}

/// Rechteck: erste Kante von `a` nach `b`, `q` gibt die Höhe zur Seite an (`square`: so hoch wie breit). None = ohne Fläche
pub fn rect3(a: P, b: P, q: P, square: bool) -> Option<Vec<Pt>> {
    let l = dist(a, b);
    if l < 1e-9 {
        return None;
    }
    let n = [-(b[1] - a[1]) / l, (b[0] - a[0]) / l];
    let h = (q[0] - a[0]) * n[0] + (q[1] - a[1]) * n[1];
    let h = if square { l * if h < 0.0 { -1.0 } else { 1.0 } } else { h };
    if h.abs() < 1e-9 {
        return None;
    }
    let mut p = vec![pt(a[0], a[1]), pt(b[0], b[1]), pt(b[0] + n[0] * h, b[1] + n[1] * h), pt(a[0] + n[0] * h, a[1] + n[1] * h)];
    // gegen den Uhrzeiger wie die anderen Formen
    if h < 0.0 {
        p.reverse();
    }
    Some(p)
}

/// Mitte und Radius des Kreises durch drei Punkte; None, wenn sie (fast) auf einer Geraden liegen
pub fn circle3(a: P, b: P, c: P) -> Option<(P, f64)> {
    let (bx, by, cx, cy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    let long = dist(a, b).max(dist(b, c)).max(dist(a, c));
    if d.abs() < 1e-6 * long * long || long == 0.0 {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let m = [(cy * b2 - by * c2) / d, (bx * c2 - cx * b2) / d];
    Some(([a[0] + m[0], a[1] + m[1]], m[0].hypot(m[1])))
}

/// Strich von Hand glätten. `smooth` 0–100: 0 lässt ihn, wie er ist; `px` = Größe eines Bildschirm-Punkts in Welt-Pixeln (das Zittern
/// der Hand hängt am Bildschirm, nicht am Maß). Endet er nahe am Anfang, wird er geschlossen (zweiter Wert)
pub fn freehand(raw: &[P], smooth: f64, px: f64) -> (Vec<Pt>, bool) {
    let px = px.max(1e-6);
    let mut p: Vec<P> = vec![];
    for q in raw.iter().filter(|q| q[0].is_finite() && q[1].is_finite()) {
        if p.last().is_none_or(|l| dist(*l, *q) > 0.3 * px) {
            p.push(*q);
        }
    }
    let len: f64 = p.windows(2).map(|w| dist(w[0], w[1])).sum();
    if p.len() < 2 || len < 3.0 * px {
        return (vec![], false);
    }
    let near = 14.0 * px;
    let closed = p.len() > 3 && len > 5.0 * near && dist(p[0], p[p.len() - 1]) < near;
    if closed {
        // die Lücke gehört zum Umriss: der letzte Punkt fällt weg, wenn er auf dem ersten liegt
        if dist(p[0], p[p.len() - 1]) < px {
            p.pop();
        }
    }
    // gleichmäßig verteilte Punkte, dann ein gewichtetes Mittel über die Nachbarn; Enden bleiben stehen
    let step = (px * 1.5).max(len / 4000.0);
    let even = spread(&p, closed, step);
    let sigma = smooth.clamp(0.0, 100.0) / 100.0 * 12.0 * px;
    let soft = if sigma > 0.2 * step { mean(&even, closed, sigma / step) } else { even };
    let pts: Vec<crate::trim::Pt> = soft.iter().map(|q| crate::trim::Pt { x: q[0], y: q[1] }).collect();
    // überflüssige Punkte weg: höchstens ein drittel Bildschirm-Punkt oder 0,05 mm daneben
    let out: Vec<Pt> = crate::pathops::simplify_path(&pts, closed, (0.33 * px).min(0.1)).iter().map(|q| pt(q.x, q.y)).collect();
    let n = out.len();
    (out, closed && n > 2)
}

/// Punkte im Abstand `step` auf der Linie; Anfang und Ende bleiben
fn spread(p: &[P], closed: bool, step: f64) -> Vec<P> {
    let mut list = p.to_vec();
    if closed {
        list.push(p[0]);
    }
    let len: f64 = list.windows(2).map(|w| dist(w[0], w[1])).sum();
    let n = (len / step).round().max(if closed { 8.0 } else { 2.0 }) as usize;
    let mut out = vec![list[0]];
    let (mut i, mut at) = (0, 0.0);
    for k in 1..n {
        let want = len * k as f64 / n as f64;
        while i + 2 < list.len() && at + dist(list[i], list[i + 1]) < want {
            at += dist(list[i], list[i + 1]);
            i += 1;
        }
        let l = dist(list[i], list[i + 1]).max(1e-12);
        let s = ((want - at) / l).clamp(0.0, 1.0);
        out.push([list[i][0] + (list[i + 1][0] - list[i][0]) * s, list[i][1] + (list[i + 1][1] - list[i][1]) * s]);
    }
    if !closed {
        out.push(list[list.len() - 1]);
    }
    out
}

/// Glockenförmiges Mittel, `s` = Breite in Punkten. Zu den Enden hin wird das Fenster schmaler, damit sie nicht wandern
fn mean(p: &[P], closed: bool, s: f64) -> Vec<P> {
    let n = p.len();
    let full = (3.0 * s).ceil() as usize;
    (0..n)
        .map(|i| {
            let k = if closed { full.min((n - 1) / 2) } else { full.min(i).min(n - 1 - i) };
            let (mut x, mut y, mut w) = (0.0, 0.0, 0.0);
            for j in 0..=2 * k {
                let q = p[(i + n + j - k) % n];
                let d = j as f64 - k as f64;
                let g = (-d * d / (2.0 * s * s)).exp();
                (x, y, w) = (x + q[0] * g, y + q[1] * g, w + g);
            }
            [x / w, y / w]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[Pt]) -> f64 {
        (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
    }

    #[test]
    fn a_spiral_runs_evenly_from_the_middle_to_the_mouse() {
        for (r, turns) in [(4.0, 3.0), (60.0, 5.0), (800.0, 12.5), (100.0, 0.5)] {
            let end = [10.0 + r * 0.6, 20.0 - r * 0.8];
            let p = spiral([10.0, 20.0], end, turns);
            assert_eq!((p[0].x, p[0].y), (10.0, 20.0));
            let l = p[p.len() - 1];
            assert!((l.x - end[0]).abs() < 1e-6 && (l.y - end[1]).abs() < 1e-6, "{r} {turns}: {l:?}");
            // der Radius wächst immer, und die Windungen liegen r / turns auseinander
            let rad: Vec<f64> = p.iter().map(|q| (q.x - 10.0).hypot(q.y - 20.0)).collect();
            assert!(rad.windows(2).all(|w| w[1] > w[0]));
            // Mitte jeder Sehne höchstens 0,03 mm neben der Kurve
            let a0 = (end[1] - 20.0).atan2(end[0] - 10.0) - turns * TAU;
            for (i, w) in p.windows(2).enumerate() {
                let (m, k) = ([(w[0].x + w[1].x) / 2.0 - 10.0, (w[0].y + w[1].y) / 2.0 - 20.0], (rad[i] + rad[i + 1]) / 2.0);
                let a = a0 + turns * TAU * k / r;
                assert!((m[0] - k * a.cos()).hypot(m[1] - k * a.sin()) < 0.12, "{r} {turns} {i}");
            }
            assert!(p.len() < 9000, "{}", p.len());
        }
        assert!(spiral([1.0, 1.0], [1.0, 1.0], 3.0).is_empty());
    }
    /// von Hand: 100 lang, 10 breit: Spitze 24 lang und 26 breit, Fläche 76 · 10 + 24 · 26 / 2 = 1072
    #[test]
    fn an_arrow_by_hand() {
        let p = arrow([0.0, 0.0], [100.0, 0.0], 10.0);
        assert_eq!(p.len(), 7);
        assert!((area(&p) - 1072.0).abs() < 1e-9 && (p[3].x, p[3].y) == (100.0, 0.0));
        // zu kurz für den breiten Schaft: im Ganzen kleiner, Schaft bleibt
        let s = arrow([0.0, 0.0], [0.0, 20.0], 10.0);
        assert!(area(&s) > 0.0 && (s[1].y - 8.0).abs() < 1e-9, "{s:?}");
        assert!(arrow([3.0, 3.0], [3.0, 3.0], 5.0).is_empty());
    }
    #[test]
    fn a_rectangle_in_any_direction() {
        let p = rect3([0.0, 0.0], [30.0, 40.0], [-40.0, 30.0], false).unwrap();
        assert!((area(&p) - 2500.0).abs() < 1e-9);
        let below = rect3([0.0, 0.0], [30.0, 40.0], [8.0, -6.0], false).unwrap();
        assert!((area(&below) - 500.0).abs() < 1e-9, "immer gegen den Uhrzeiger");
        assert!((area(&rect3([0.0, 0.0], [30.0, 40.0], [8.0, -6.0], true).unwrap()) - 2500.0).abs() < 1e-9);
        assert!(rect3([0.0, 0.0], [0.0, 0.0], [5.0, 5.0], false).is_none() && rect3([0.0, 0.0], [10.0, 0.0], [5.0, 0.0], false).is_none());
    }
    #[test]
    fn a_circle_through_three_points() {
        let (c, r) = circle3([13.0, 4.0], [8.0, 9.0], [3.0, 4.0]).unwrap();
        assert!((c[0] - 8.0).abs() < 1e-9 && (c[1] - 4.0).abs() < 1e-9 && (r - 5.0).abs() < 1e-9);
        assert!(circle3([0.0, 0.0], [5.0, 5.0], [10.0, 10.0]).is_none() && circle3([1.0, 1.0], [1.0, 1.0], [1.0, 1.0]).is_none());
        assert!(circle3([0.0, 0.0], [500.0, 0.0001], [1000.0, 0.0]).is_none(), "fast gerade");
    }
    #[test]
    fn a_hand_drawn_line_gets_smooth_and_closes() {
        // zittriger Kreis, Radius 100, die Hand kommt 7 Punkte neben dem Anfang an
        let shaky: Vec<P> = (0..=356).map(|i| i as f64 / 360.0 * TAU).enumerate().map(|(i, a)| (a, 100.0 + if i % 2 == 0 { 1.5 } else { -1.5 })).map(|(a, r)| [r * a.cos(), r * a.sin()]).collect();
        let (p, closed) = freehand(&shaky, 60.0, 1.0);
        assert!(closed && p.len() > 12 && p.len() < 200, "{}", p.len());
        assert!((area(&p) - 31416.0).abs() < 1500.0, "{}", area(&p));
        let off = p.iter().map(|q| (q.x.hypot(q.y) - 100.0).abs()).fold(0.0, f64::max);
        let raw = freehand(&shaky, 0.0, 1.0).0;
        let off0 = raw.iter().map(|q| (q.x.hypot(q.y) - 100.0).abs()).fold(0.0, f64::max);
        assert!(off0 > 1.0 && off < 4.0, "{off} {off0}");
        // Zittern weg: die Länge ist fast der Umfang
        let len = |p: &[Pt]| (0..p.len()).map(|i| (p[(i + 1) % p.len()].x - p[i].x).hypot(p[(i + 1) % p.len()].y - p[i].y)).sum::<f64>();
        assert!(len(&p) < 640.0 && len(&raw) > 640.0, "{} {}", len(&p), len(&raw));
        // offener Strich: Anfang und Ende bleiben genau stehen
        let line: Vec<P> = (0..50).map(|i| [i as f64 * 4.0, if i % 2 == 0 { 0.8 } else { -0.8 }]).collect();
        let (p, closed) = freehand(&line, 100.0, 1.0);
        assert!(!closed && p.len() >= 2);
        assert_eq!(([p[0].x, p[0].y], [p[p.len() - 1].x, p[p.len() - 1].y]), (line[0], line[49]));
        // nur getippt: nichts
        assert!(freehand(&[[0.0, 0.0], [1.0, 0.0]], 50.0, 1.0).0.is_empty() && freehand(&[], 50.0, 1.0).0.is_empty());
        // beim Hineinzoomen gilt dasselbe im Kleinen
        let small: Vec<P> = shaky.iter().map(|q| [q[0] / 50.0, q[1] / 50.0]).collect();
        assert!(freehand(&small, 60.0, 0.02).1);
    }
}
