//! UMRISSE FÜR SCHILDER, BÖDEN UND SCHEIBEN: Herz, Blume, Blatt, Apfel, Katze … als eine große Fläche, auf die noch etwas passt. Alle
//! Generatoren mit einer Form zum Aussuchen holen sie von hier; was eine Form nicht kann, lässt ihr Generator weg.
//! Ring ohne doppelten Endpunkt, gegen den Uhrzeiger. Die Mitte (0, 0) ist die breiteste Stelle, das größere Maß ist genau `s`.
use crate::flatkit::{area_of, circle, soften, tidy, tidy_by, union, XY};
use crate::motifs::{bounds, gap, widest};
use std::rc::Rc;
use std::f64::consts::PI;

/// alle Umrisse; die Namen stehen in den Texten `form.<id>`
pub const ALL: [&str; 17] = ["heart", "flower", "clover", "star", "sun", "leaf", "drop", "cloud", "egg", "apple", "shield", "house", "tree", "cat", "bear", "hexagon", "octagon"];

fn heart(s: f64) -> Vec<XY> {
    (0..300).map(|i| -2.0 * PI * i as f64 / 300.0).map(|a| [16.0 * s * a.sin().powi(3), s * (13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos())]).collect()
}
fn ngon(n: usize, r: f64, turn: f64) -> Vec<XY> {
    (0..n).map(|i| turn + 2.0 * PI * i as f64 / n as f64).map(|a| [r * a.cos(), r * a.sin()]).collect()
}
/// Zacken, die erste zeigt nach oben
fn star(n: usize, inner: f64) -> Vec<XY> {
    (0..2 * n).map(|i| (PI / 2.0 + PI * i as f64 / n as f64, if i % 2 == 0 { 100.0 } else { 100.0 * inner })).map(|(a, r)| [r * a.cos(), r * a.sin()]).collect()
}
fn oval(c: XY, a: f64, b: f64) -> Vec<XY> {
    circle([0.0; 2], 1000.0).into_iter().map(|q| [c[0] + a * q[0] / 1000.0, c[1] + b * q[1] / 1000.0]).collect()
}
/// alles zusammen als ein Ring
fn one(list: Vec<Vec<XY>>) -> Vec<XY> {
    let l: Vec<_> = list.into_iter().map(area_of).collect();
    let m = union(l[0].clone(), &l[1..]).unwrap_or_default();
    let ring = m.into_iter().filter_map(|p| p.into_iter().next()).max_by_key(Vec::len).unwrap_or_default();
    ring[..ring.len().saturating_sub(1)].to_vec()
}

/// Rohform, ungefähr 200 groß: Ring, dazu wie rund die äußeren und die inneren Ecken werden
fn raw(id: &str) -> Option<(Vec<XY>, f64, f64)> {
    Some(match id {
        "heart" => (heart(6.0), 3.0, 14.0),
        "flower" => (one((0..6).map(|i| PI / 2.0 + PI * i as f64 / 3.0).map(|a| circle([58.0 * a.cos(), 58.0 * a.sin()], 40.0)).chain([circle([0.0; 2], 62.0)]).collect()), 0.0, 14.0),
        "clover" => {
            let leaf = |k: usize| {
                let (s, c) = (PI / 2.0 * k as f64).sin_cos();
                heart(3.3).into_iter().map(|q| [q[0], q[1] + 52.0]).map(|q| [q[0] * c - q[1] * s, q[0] * s + q[1] * c]).collect::<Vec<XY>>()
            };
            (one((0..4).map(leaf).chain([circle([0.0; 2], 42.0)]).collect()), 0.0, 9.0)
        }
        "star" => (star(5, 0.56), 9.0, 9.0),
        "sun" => (star(12, 0.8), 4.0, 4.0),
        "leaf" => {
            // zwei Bögen, unten ein kurzer Stiel
            let up = |i: usize| { let y = 100.0 - 200.0 * i as f64 / 60.0; [66.0 * (1.0 - (y / 100.0).powi(2)).powf(0.85) * (1.0 - 0.18 * y / 100.0), y] };
            let mut p: Vec<XY> = (0..60).map(up).map(|q| [-q[0], q[1]]).collect();
            p.extend((0..60).map(|i| up(60 - i)));
            (one(vec![p, vec![[-7.5, -122.0], [7.5, -122.0], [7.5, -70.0], [-7.5, -70.0]]]), 3.0, 8.0)
        }
        "drop" => ((0..300).map(|i| -2.0 * PI * i as f64 / 300.0).map(|a| [-96.0 * a.sin() * (a / 2.0).sin().abs().powf(1.2), 100.0 * a.cos()]).collect(), 4.0, 0.0),
        "cloud" => (one(vec![oval([-58.0, -14.0], 42.0, 40.0), oval([-20.0, 24.0], 48.0, 46.0), oval([38.0, 14.0], 42.0, 40.0), oval([66.0, -18.0], 36.0, 36.0), vec![[-58.0, -54.0], [66.0, -54.0], [66.0, 10.0], [-58.0, 10.0]]]), 0.0, 18.0),
        "egg" => ((0..240).map(|i| 2.0 * PI * i as f64 / 240.0).map(|a| [78.0 * a.cos() * (1.0 - 0.17 * a.sin()), 100.0 * a.sin()]).collect(), 0.0, 0.0),
        "apple" => {
            let body = one(vec![oval([-32.0, 0.0], 56.0, 78.0), oval([32.0, 0.0], 56.0, 78.0), oval([0.0, -14.0], 60.0, 56.0)]);
            // Blatt am Stiel, breit genug zum Schneiden
            let leaf: Vec<XY> = (0..=24).map(|i| i as f64 / 24.0).map(|u| [4.0 + 52.0 * u, 74.0 + 30.0 * u + 15.0 * (PI * u).sin()]).chain((1..24).rev().map(|i| i as f64 / 24.0).map(|u| [4.0 + 52.0 * u, 74.0 + 30.0 * u - 15.0 * (PI * u).sin()])).collect();
            (one(vec![body, leaf.into_iter().rev().collect(), vec![[-7.0, 40.0], [7.0, 40.0], [9.0, 92.0], [-4.0, 92.0]]]), 3.0, 7.0)
        }
        "shield" => {
            let side: Vec<XY> = (0..=40).map(|i| i as f64 / 40.0).map(|u| [82.0 * (1.0 - u.powf(2.2)), 30.0 - 130.0 * u]).collect();
            let mut p = vec![[0.0, 96.0]];
            // oben zwei flache Bögen zur Mitte
            p.extend((1..=20).map(|i| i as f64 / 20.0).map(|u| [-82.0 * u, 96.0 - 12.0 * (PI * u).sin() - 6.0 * u]));
            p.extend(side.iter().map(|q| [-q[0], q[1]]));
            p.extend(side.iter().rev().skip(1));
            p.extend((1..=20).rev().map(|i| i as f64 / 20.0).map(|u| [82.0 * u, 96.0 - 12.0 * (PI * u).sin() - 6.0 * u]));
            (p, 5.0, 0.0)
        }
        "house" => (vec![[-76.0, -88.0], [76.0, -88.0], [76.0, 10.0], [92.0, 10.0], [0.0, 96.0], [-92.0, 10.0], [-76.0, 10.0]], 6.0, 3.0),
        "tree" => {
            let r: [XY; 9] = [[0.0, 112.0], [42.0, 58.0], [26.0, 58.0], [64.0, 4.0], [44.0, 4.0], [86.0, -62.0], [17.0, -62.0], [17.0, -88.0], [0.0, -88.0]];
            (r.iter().take(8).map(|q| [-q[0], q[1]]).chain(r.iter().rev().skip(1).take(7).copied()).collect(), 5.0, 5.0)
        }
        "cat" => {
            let ear = |s: f64| { let p = vec![[s * 84.0, 6.0], [s * 78.0, 104.0], [s * 14.0, 56.0], [s * 20.0, 0.0]]; if s > 0.0 { p } else { p.into_iter().rev().collect() } };
            (one(vec![oval([0.0, 0.0], 92.0, 74.0), ear(1.0), ear(-1.0)]), 6.0, 20.0)
        }
        "bear" => (one(vec![oval([0.0, 0.0], 86.0, 78.0), circle([-60.0, 62.0], 32.0), circle([60.0, 62.0], 32.0)]), 0.0, 14.0),
        "hexagon" => (ngon(6, 100.0, 0.0), 8.0, 0.0),
        "octagon" => (ngon(8, 100.0, PI / 8.0), 8.0, 0.0),
        _ => return None,
    })
}

/// Umriss, dessen größeres Maß `s` ist
pub fn contour(id: &str, s: f64) -> Option<Vec<XY>> {
    let (r, out, inner) = raw(id)?;
    // beim Runden bleiben an den Übergängen manchmal winzige Haken stehen
    let r = if out > 0.0 || inner > 0.0 { tidy_by(soften(&r, out, inner), 1.0) } else { r };
    let b = bounds(&r);
    let k = s / (b[2] - b[0]).max(b[3] - b[1]);
    let (mut c, _) = widest(&r);
    // alle Formen außer dem Apfel (Blatt) sind links und rechts gleich: genau in die Mitte
    if (c[0] - (b[0] + b[2]) / 2.0).abs() < 2.0 {
        c[0] = (b[0] + b[2]) / 2.0;
    }
    let mut p: Vec<XY> = tidy(r.into_iter().map(|q| [(q[0] - c[0]) * k, (q[1] - c[1]) * k]).collect());
    // keine Punkte dicht an dicht: die Maschine ruckelt sonst
    let near = |a: &XY, b: &XY| (a[0] - b[0]).hypot(a[1] - b[1]) < 4e-4 * s;
    p.dedup_by(|a, b| near(a, b));
    while p.len() > 3 && near(&p[0], &p[p.len() - 1]) {
        p.pop();
    }
    Some(p)
}
/// … auf Breite und Höhe gebracht, unten links bei (0, 0)
pub fn sized(id: &str, w: f64, h: f64) -> Option<Vec<XY>> {
    let r = contour(id, 200.0)?;
    let b = bounds(&r);
    Some(r.into_iter().map(|q| [(q[0] - b[0]) / (b[2] - b[0]) * w, (q[1] - b[1]) / (b[3] - b[1]) * h]).collect())
}
/// wie `sized`, aber mit der Mitte bei (0, 0). Der letzte Umriss bleibt gemerkt: Lochmuster fragen für jeden Punkt danach
pub fn centred(id: &str, w: f64, h: f64) -> Option<Rc<Vec<XY>>> {
    type Kept = Option<((String, u64, u64), Rc<Vec<XY>>)>;
    thread_local!(static LAST: std::cell::RefCell<Kept> = const { std::cell::RefCell::new(None) });
    if !ALL.contains(&id) {
        return None;
    }
    LAST.with(|l| {
        let mut l = l.borrow_mut();
        if let Some((k, r)) = l.as_ref() {
            if k.0 == id && k.1 == w.to_bits() && k.2 == h.to_bits() {
                return Some(r.clone());
            }
        }
        let r = Rc::new(sized(id, w, h)?.into_iter().map(|q| [q[0] - w / 2.0, q[1] - h / 2.0]).collect::<Vec<XY>>());
        *l = Some(((id.to_string(), w.to_bits(), h.to_bits()), r.clone()));
        Some(r)
    })
}
/// Umriss, in den genau ein Kreis mit Radius `r` um (0, 0) passt
pub fn around(id: &str, r: f64) -> Option<Vec<XY>> {
    let q = contour(id, 200.0)?;
    let k = r / gap(&q, [0.0; 2]).max(1.0);
    Some(q.into_iter().map(|q| [q[0] * k, q[1] * k]).collect())
}
/// Höhe der Oberkante genau über der Mitte (x = 0); bei Katze und Apfel ist das die Kerbe
pub fn top(ring: &[XY]) -> f64 {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()])).filter(|(a, b)| (a[0] > 0.0) != (b[0] > 0.0)).map(|(a, b)| a[1] + (b[1] - a[1]) * a[0] / (a[0] - b[0])).fold(f64::MIN, f64::max)
}
/// das größte Feld für Schrift mit Breite : Höhe = `aspect`, überall mindestens `rim` vom Rand: [x0, y0, x1, y1]
pub fn field(ring: &[XY], aspect: f64, rim: f64) -> Option<[f64; 4]> {
    let b = bounds(ring);
    let mid = (b[0] + b[2]) / 2.0;
    // passt ein Feld der halben Höhe `h` um (mid, y)? Ecken und Kanten in kleinen Schritten
    let fits = |y: f64, h: f64| {
        let w = h * aspect;
        let n = 12;
        (0..=n).map(|i| 2.0 * i as f64 / n as f64 - 1.0).all(|t| [[mid + w * t, y - h], [mid + w * t, y + h], [mid - w, y + h * t], [mid + w, y + h * t]].iter().all(|q| gap(ring, *q) >= rim))
    };
    let mut best: Option<(f64, f64)> = None;
    for k in 1..40 {
        let y = b[1] + (b[3] - b[1]) * k as f64 / 40.0;
        let (mut lo, mut hi) = (best.map_or(0.0, |v| v.0), (b[3] - b[1]) / 2.0);
        if !fits(y, lo + 0.01) {
            continue;
        }
        while hi - lo > 0.01 {
            let m = (lo + hi) / 2.0;
            if fits(y, m) { lo = m } else { hi = m }
        }
        if best.is_none_or(|v| lo > v.0 + 0.02) {
            best = Some((lo, y));
        }
    }
    best.filter(|v| v.0 > 0.5).map(|(h, y)| [mid - h * aspect, y - h, mid + h * aspect, y + h])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, thinnest, wood};

    /// one ring, not crossing itself, centred on its widest spot, as large as asked, and no thin neck
    #[test]
    fn contours_are_solid_and_sized() {
        for id in ALL {
            for s in [60.0, 300.0] {
                let r = contour(id, s).unwrap();
                let b = bounds(&r);
                assert!(((b[2] - b[0]).max(b[3] - b[1]) - s).abs() < 1e-6 * s, "{id} {b:?}");
                assert!((b[2] - b[0]).min(b[3] - b[1]) > 0.55 * s, "{id}");
                let (c, q) = widest(&r);
                assert!(c[0].hypot(c[1]) < 0.03 * s && q > 0.25 * s, "{id} {c:?} {q}");
                let m = area_of(r.clone());
                // gegen den Uhrzeiger und ohne Überschneidung: Fläche wie nach dem Vereinen
                assert!(material(&m) > 0.0, "{id}");
                let u = union(m.clone(), &[]).unwrap();
                assert_eq!((u.len(), u[0].len()), (1, 1), "{id}");
                assert!((wood(&u) - wood(&m)).abs() < 1e-6 * s * s, "{id}");
                let thin = thinnest(&m).map_or(s, |t| t.0);
                assert!(thin > 0.04 * s, "{id} {thin} {:?}", thinnest(&m));
                let small = r.iter().enumerate().map(|(i, a)| { let b = r[(i + 1) % r.len()]; (a[0] - b[0]).hypot(a[1] - b[1]) }).fold(f64::MAX, f64::min);
                assert!(small > 1e-4 * s, "{id} {small}");
            }
        }
        // for a frame of any size
        let r = sized("heart", 120.0, 80.0).unwrap();
        assert_eq!(bounds(&r).map(|v| (v * 1e6).round() / 1e6), [0.0, 0.0, 120.0, 80.0]);
        assert!(contour("nope", 10.0).is_none());
    }
    #[test]
    fn a_circle_and_a_line_of_text_fit_inside() {
        for id in ALL {
            let r = around(id, 50.0).unwrap();
            assert!((gap(&r, [0.0; 2]) - 50.0).abs() < 1e-9, "{id}");
            let f = field(&r, 3.0, 4.0).unwrap();
            assert!(((f[2] - f[0]) / (f[3] - f[1]) - 3.0).abs() < 1e-9 && f[2] - f[0] > 55.0, "{id} {f:?}");
            for q in [[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]] {
                assert!(gap(&r, q) > 3.99, "{id} {f:?}");
            }
        }
        // by hand: square field in a square with 100 sides, 10 from the edge
        let f = field(&[[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]], 1.0, 10.0).unwrap();
        assert!(f.iter().zip([-40.0, -40.0, 40.0, 40.0]).all(|(a, b)| (a - b).abs() < 0.02), "{f:?}");
        assert!(field(&contour("star", 10.0).unwrap(), 6.0, 4.0).is_none());
    }
}
