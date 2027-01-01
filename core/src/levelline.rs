//! LINIE MIT GENAU EINEM ABSTAND ABLAUFEN: die Linie, auf der eine Abstands-Funktion null ist, als geschlossene Konturen.
//!
//! Für Versätze (polyoffset.rs), bei denen sich Hunderte Kreise fast in einem Punkt treffen – der letzte Ring in der Mitte von
//! Kreisen, Zahnrädern und Sternen. Dort hat jede Rechnung mit Schnittpunkten Millionen davon und lief eine halbe Minute. Hier
//! werden nur Kästchen geteilt, durch die die Linie gehen kann: Die Funktion ändert sich höchstens so schnell wie der Weg, also
//! geht sie durch kein Kästchen, dessen Mitte weiter als die halbe Diagonale von null weg ist. Am Ende läuft die Linie von
//! Kästchen zu Kästchen („Marching Squares“). Das kann nicht hängen bleiben und keine Lücke lassen; Ecken werden um höchstens
//! ein Kästchen abgeschnitten.
use crate::polyoffset::P;
use std::collections::HashMap;

/// so viele Kästchen höchstens in einer Größe
const MOST: usize = 150_000;
/// solange es so wenige sind, wird weiter geteilt (winzige Reste gehen sonst verloren)
const FEW: usize = 1_500;
/// kleiner als das wird kein Kästchen (mm)
const TINY: f64 = 1e-4;

/// Schnittpunkt der Linie mit einer Kästchen-Kante: linke untere Ecke der Kante, true = Kante nach oben
type Key = (u32, u32, bool);

/// `f(p, genau)`: > 0 in der gesuchten Fläche, < 0 daneben, höchstens so steil wie der Weg. Ist sie sicher weiter als `genau` unter
/// null, darf sie irgendeinen Wert unter −`genau` nennen. `area` = Rahmen (kleinstes X, Y, größtes X, Y), in dem die Fläche ganz liegt,
/// `size` = gewünschte Kästchen in mm. Antwort: Konturen gegen den Uhrzeigersinn (Löcher andersherum), je Kontur mit vielen Punkten.
/// None: so fein geht es nicht
pub fn rings(f: impl Fn(P, f64) -> f64, area: [f64; 4], size: f64) -> Option<Vec<Vec<P>>> {
    let (w, h) = (area[2] - area[0], area[3] - area[1]);
    if !(w.is_finite() && h.is_finite() && w >= 0.0 && h >= 0.0 && size > 0.0) {
        return None;
    }
    // etwas Luft, schief zum Raster der Zeichnung: so liegt keine Ecke genau auf einem Kästchen
    let mut s = (w.max(h) * 1.0123).max(4.0 * TINY);
    let (x0, y0) = (area[0] - (s - w) * 0.4871, area[1] - (s - h) * 0.5127);
    let mut cells: Vec<(u32, u32)> = vec![(0, 0)];
    let mut depth = 0;
    loop {
        let half = s * std::f64::consts::FRAC_1_SQRT_2;
        let reach = half * (1.0 + 1e-9) + 1e-12;
        cells.retain(|&(i, j)| f([x0 + (i as f64 + 0.5) * s, y0 + (j as f64 + 0.5) * s], reach).abs() <= reach);
        if cells.is_empty() {
            return Some(vec![]);
        }
        let fine = s <= size;
        if (fine && (cells.len() > FEW || s <= TINY)) || cells.len() > MOST || depth >= 30 {
            if !fine {
                return None;
            }
            break;
        }
        cells = cells.iter().flat_map(|&(i, j)| [(2 * i, 2 * j), (2 * i + 1, 2 * j), (2 * i, 2 * j + 1), (2 * i + 1, 2 * j + 1)]).collect();
        s /= 2.0;
        depth += 1;
    }
    let at = |i: u32, j: u32| [x0 + i as f64 * s, y0 + j as f64 * s];
    let mut corner: HashMap<(u32, u32), f64> = HashMap::with_capacity(cells.len() * 2);
    let mut next: HashMap<Key, Key> = HashMap::new();
    for &(i, j) in &cells {
        // Ecken gegen den Uhrzeigersinn, Kanten von Ecke k nach k + 1
        let v = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(x, y)| *corner.entry((x, y)).or_insert_with(|| f(at(x, y), f64::INFINITY)) >= 0.0);
        let edge: [Key; 4] = [(i, j, false), (i + 1, j, true), (i, j + 1, false), (i, j, true)];
        // die Linie verlässt das Kästchen, wo es von innen nach außen geht, und kommt herein, wo es von außen nach innen geht:
        // die Fläche liegt links von ihr
        let out: Vec<usize> = (0..4).filter(|&k| v[k] && !v[(k + 1) % 4]).collect();
        let inn: Vec<usize> = (0..4).filter(|&k| !v[k] && v[(k + 1) % 4]).collect();
        match (out.len(), inn.len()) {
            (0, 0) => {}
            (1, 1) => {
                next.insert(edge[out[0]], edge[inn[0]]);
            }
            _ => {
                // zwei gegenüberliegende Ecken in der Fläche: die Mitte sagt, ob sie zusammenhängen
                let joined = f([x0 + (i as f64 + 0.5) * s, y0 + (j as f64 + 0.5) * s], f64::INFINITY) >= 0.0;
                for &o in &out {
                    let e = if joined { (o + 1) % 4 } else { (o + 3) % 4 };
                    next.insert(edge[o], edge[e]);
                }
            }
        }
    }
    // genaue Stelle auf der Kante: zwischen zwei Ecken ist der Abstand fast gerade, wenige Schritte genügen
    let spot = |k: Key| -> P {
        let (p, q) = (at(k.0, k.1), if k.2 { at(k.0, k.1 + 1) } else { at(k.0 + 1, k.1) });
        let value = |x: u32, y: u32| corner.get(&(x, y)).copied().unwrap_or(0.0);
        let (mut a, mut b) = ((0.0, value(k.0, k.1)), (1.0, if k.2 { value(k.0, k.1 + 1) } else { value(k.0 + 1, k.1) }));
        let on = |t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
        let mut t = 0.5;
        for round in 0..16 {
            let den = a.1 - b.1;
            t = if round % 4 == 3 || den == 0.0 { (a.0 + b.0) / 2.0 } else { (a.0 + (b.0 - a.0) * a.1 / den).clamp(a.0, b.0) };
            let v = f(on(t), f64::INFINITY);
            if v.abs() < 1e-7 {
                break;
            }
            if (v >= 0.0) == (a.1 >= 0.0) { a = (t, v) } else { b = (t, v) }
        }
        on(t)
    };
    let mut starts: Vec<Key> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut out = vec![];
    for start in starts {
        let Some(mut k) = next.remove(&start) else { continue };
        let mut ring = vec![spot(start)];
        while k != start {
            ring.push(spot(k));
            // (kann nicht passieren: die Linie geht durch kein Kästchen, das weggefallen ist)
            k = next.remove(&k)?;
        }
        out.push(ring);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyoffset::polygon_area;

    fn disc(c: P, r: f64) -> impl Fn(P, f64) -> f64 {
        move |p: P, _: f64| r - (p[0] - c[0]).hypot(p[1] - c[1])
    }

    #[test]
    fn a_circle_is_one_closed_ring() {
        for r in [0.002, 0.3, 20.0] {
            let l = rings(disc([3.0, 4.0], r), [3.0 - r, 4.0 - r, 3.0 + r, 4.0 + r], 0.05).unwrap();
            assert_eq!(l.len(), 1, "{r}");
            assert!((polygon_area(&l[0]) - std::f64::consts::PI * r * r).abs() < 0.02 * r * r + 1e-3 * r, "{r}: {}", polygon_area(&l[0]));
            assert!(l[0].iter().all(|p| ((p[0] - 3.0).hypot(p[1] - 4.0) - r).abs() < 1e-6), "{r}: every point has exactly this distance");
        }
    }

    #[test]
    fn two_areas_and_a_hole() {
        let f = |p: P, n: f64| disc([0.0, 0.0], 5.0)(p, n).min(-disc([0.0, 0.0], 2.0)(p, n)).max(disc([12.0, 0.0], 1.0)(p, n));
        let mut a: Vec<f64> = rings(f, [-5.0, -5.0, 13.0, 5.0], 0.05).unwrap().iter().map(|l| polygon_area(l)).collect();
        a.sort_by(f64::total_cmp);
        let pi = std::f64::consts::PI;
        assert!(a.len() == 3 && (a[0] + 4.0 * pi).abs() < 0.05 && (a[1] - pi).abs() < 0.05 && (a[2] - 25.0 * pi).abs() < 0.05, "the hole runs the other way: {a:?}");
    }

    #[test]
    fn nothing_there_and_far_too_big() {
        assert_eq!(rings(|p: P, _| -1e-3 - p[0].hypot(p[1]), [-5.0, -5.0, 5.0, 5.0], 0.05), Some(vec![]));
        assert_eq!(rings(disc([0.0, 0.0], 9e4), [-9e4, -9e4, 9e4, 9e4], 0.01), None, "a line of half a kilometre in hundredths is refused, not calculated for minutes");
        assert_eq!(rings(disc([0.0, 0.0], 1.0), [f64::NAN, 0.0, 1.0, 1.0], 0.01), None);
    }
}
