//! KANTEN NACH ZEILEN SORTIERT – „liegt der Punkt in der Fläche?“ und „welche Kanten berühren diesen Streifen?“, ohne jedes
//! Mal alle Kanten durchzugehen. Bei vielen oder sehr feinen Umrissen macht das aus Minuten Millisekunden.
//! Die Rechnung je Kante ist dieselbe wie in `nameconnect::in_region`, das Ergebnis also auf den Punkt gleich.

use crate::shapes::Pt;

type P = [f64; 2];

pub struct EdgeRows {
    y0: f64,
    step: f64,
    /// Zeile k: `edges[start[k]..start[k + 1]]`, je Kante auch die Zeile, in der sie anfängt
    start: Vec<usize>,
    edges: Vec<(P, P, usize)>,
}

impl EdgeRows {
    /// geschlossene Ringe, Kante von `r[i]` zu seinem Nachbarn davor
    pub fn new<'a>(rings: impl Iterator<Item = &'a [P]> + Clone) -> EdgeRows {
        let (mut lo, mut hi, mut n) = (f64::INFINITY, f64::NEG_INFINITY, 0usize);
        for q in rings.clone().flatten() {
            lo = lo.min(q[1]);
            hi = hi.max(q[1]);
            n += 1;
        }
        // rund vier Kanten je Zeile und Umlauf reichen; mehr Zeilen kosten nur Speicher
        let count = (n / 4).clamp(1, 4096);
        let step = (hi - lo) / count as f64;
        let mut out = EdgeRows { y0: lo, step: if step.is_finite() && step > 0.0 { step } else { 1.0 }, start: vec![0; count + 1], edges: Vec::new() };
        let all = || rings.clone().flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + r.len() - 1) % r.len()])));
        let rows = |o: &EdgeRows, a: P, b: P| (o.row(a[1].min(b[1])), o.row(a[1].max(b[1])));
        // erst zählen, dann einsortieren
        for (a, b) in all() {
            let (s, e) = rows(&out, a, b);
            (s..=e).for_each(|k| out.start[k + 1] += 1);
        }
        for k in 0..count {
            out.start[k + 1] += out.start[k];
        }
        let mut at = out.start.clone();
        out.edges = vec![([0.0; 2], [0.0; 2], 0); at[count]];
        for (a, b) in all() {
            let (s, e) = rows(&out, a, b);
            for k in s..=e {
                out.edges[at[k]] = (a, b, s);
                at[k] += 1;
            }
        }
        out
    }

    fn row(&self, y: f64) -> usize {
        // außerhalb und NaN: erste bzw. letzte Zeile (Umwandeln schneidet ab)
        (((y - self.y0) / self.step) as usize).min(self.start.len() - 2)
    }

    /// Kanten, die über die Höhe `y` gehen können: jede genau einmal
    pub fn at(&self, y: f64) -> impl Iterator<Item = (P, P)> + '_ {
        let k = self.row(y);
        self.edges[self.start[k]..self.start[k + 1]].iter().map(|e| (e.0, e.1))
    }

    /// Kanten, die den Streifen berühren können: jede genau einmal
    pub fn strip(&self, y0: f64, y1: f64) -> impl Iterator<Item = (P, P)> + '_ {
        let (s, e) = (self.row(y0), self.row(y1));
        (s..=e).flat_map(move |k| self.edges[self.start[k]..self.start[k + 1]].iter().filter(move |x| k == s || x.2 == k).map(|x| (x.0, x.1)))
    }

    /// Punkt in der Fläche (gerade/ungerade über alle Ringe)
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.at(y).filter(|&([xi, yi], [xj, yj])| (yi > y) != (yj > y) && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi).count() % 2 == 1
    }
}

/// Ein Umriss, der oft gefragt wird, ob ein Punkt in ihm liegt: dieselbe Antwort wie `shapes::point_in_path`
pub struct Outline {
    lo: P,
    hi: P,
    rows: EdgeRows,
}
impl Outline {
    pub fn new(ring: &[P]) -> Outline {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for q in ring {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        // etwas Luft: am Rand selbst entscheidet die Rechnung, nicht der Rahmen
        let m = 1e-6 * (1.0 + lo.iter().chain(&hi).fold(0.0, |m: f64, v| m.max(v.abs())));
        Outline { lo: lo.map(|v| v - m), hi: hi.map(|v| v + m), rows: EdgeRows::new(std::iter::once(ring)) }
    }
    pub fn of(pts: &[Pt]) -> Outline {
        Outline::new(&pts.iter().map(|q| [q.x, q.y]).collect::<Vec<P>>())
    }
    pub fn holds(&self, x: f64, y: f64) -> bool {
        x >= self.lo[0] && x <= self.hi[0] && y >= self.lo[1] && y <= self.hi[1] && self.rows.inside(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nameconnect::in_region;
    use crate::polyclip::Multi;

    fn rnd(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as f64 / (1u64 << 31) as f64
    }

    #[test]
    fn same_answer_as_going_through_every_edge() {
        let mut seed = 7;
        for round in 0..60 {
            let mut m: Multi = Vec::new();
            for _ in 0..1 + round % 9 {
                let (cx, cy, r, n) = (rnd(&mut seed) * 100.0, rnd(&mut seed) * 100.0, 5.0 + rnd(&mut seed) * 60.0, 3 + (rnd(&mut seed) * 40.0) as usize);
                // jede dritte Runde mit ganzen Zahlen: waagerechte Kanten und Punkte genau auf einer Zeile
                let f = |v: f64| if round % 3 == 0 { v.round() } else { v };
                let ring = |k: f64| (0..n).map(|i| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| [f(cx + k * r * c), f(cy + k * r * s)]).collect::<Vec<_>>();
                m.push(vec![ring(1.0), ring(0.5)]);
            }
            let e = EdgeRows::new(m.iter().flatten().map(Vec::as_slice));
            let ys: Vec<f64> = m.iter().flatten().flatten().map(|q| q[1]).collect();
            for k in 0..400 {
                let (x, y) = (rnd(&mut seed) * 260.0 - 80.0, if k % 2 == 0 { rnd(&mut seed) * 260.0 - 80.0 } else { ys[k % ys.len()] });
                assert_eq!(e.inside(x, y), in_region(&m, x, y), "{round} {x} {y}");
            }
            // Streifen: alle Kanten, die ihn berühren, keine doppelt
            for _ in 0..20 {
                let a = rnd(&mut seed) * 260.0 - 80.0;
                let b = a + rnd(&mut seed) * 30.0;
                let touch = |p: &P, q: &P| p[1].min(q[1]) <= b && p[1].max(q[1]) >= a;
                let got: Vec<(P, P)> = e.strip(a, b).filter(|(p, q)| touch(p, q)).collect();
                let want: usize = m.iter().flatten().map(|r| (0..r.len()).filter(|&i| touch(&r[i], &r[(i + r.len() - 1) % r.len()])).count()).sum();
                assert_eq!(got.len(), want);
            }
        }
    }

    #[test]
    fn outline_answers_like_point_in_path() {
        let mut seed = 3;
        for round in 0..200 {
            let n = 3 + round % 50;
            let f = |v: f64| if round % 3 == 0 { v.round() } else { v };
            let pts: Vec<Pt> = (0..n).map(|_| Pt { x: f(rnd(&mut seed) * 30.0), y: f(rnd(&mut seed) * 30.0) }).collect();
            let o = Outline::of(&pts);
            for k in 0..200 {
                let q = if k % 4 == 0 { pts[k % n] } else { Pt { x: f(rnd(&mut seed) * 40.0 - 5.0), y: f(rnd(&mut seed) * 40.0 - 5.0) } };
                assert_eq!(o.holds(q.x, q.y), crate::shapes::point_in_path(q.x, q.y, &pts), "{round} {q:?}");
            }
        }
    }

    #[test]
    fn nothing_and_flat_rings_are_fine() {
        assert!(!EdgeRows::new(std::iter::empty::<&[P]>()).inside(0.0, 0.0));
        let flat = [[0.0, 1.0], [5.0, 1.0]];
        let e = EdgeRows::new(std::iter::once(&flat[..]));
        assert!(!e.inside(1.0, 1.0) && e.strip(0.0, 2.0).count() == 2);
    }
}
