//! RESTGITTER ZERSCHNEIDEN (Plasma): gerade Schnitte durch das Blech um die fertigen Teile herum, damit der Rest in tragbare
//! Stücke fällt – oder ein einzelner Schnitt, der den unbenutzten Teil der Platte abtrennt. Alles in mm.
//! Jeder Schnitt endet eine Fugenbreite vor dem Teil: Er trifft dessen Schnittfuge, aber nicht das Teil. Eingestochen wird
//! mitten im Abfall, von dort geht es zu beiden Enden – so liegt kein Einstichkrater an einem Teil.
use crate::shapes::Pt;

/// kürzere Stücke lohnen keinen Einstich
pub const MIN_LEN: f64 = 12.0;
/// so weit über den Blechrand hinaus (wenn das Bett es erlaubt)
pub const BEYOND: f64 = 2.0;
/// Schnitte vom Blechrand: Einstich höchstens so weit vom Rand
const FROM_EDGE: f64 = 20.0;

/// x, y, Breite, Höhe
pub type Sheet = [f64; 4];
pub type Line = [Pt; 2];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Streifen längs und quer
    Grid,
    /// nur senkrechte Schnitte (Streifen nebeneinander)
    Upright,
    /// nur waagrechte Schnitte
    Level,
    /// ein Schnitt neben allen Teilen: der Rest der Platte bleibt ganz
    Offcut,
}

/// Abschnitt der Waagrechten y = `c`, der näher als `r` an der Strecke a–b liegt (die Fläche ist konvex, also höchstens einer)
fn near(a: Pt, b: Pt, c: f64, r: f64) -> Option<[f64; 2]> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut add = |x: f64| {
        lo = lo.min(x);
        hi = hi.max(x);
    };
    for p in [a, b] {
        let h = r * r - (c - p.y) * (c - p.y);
        if h > 0.0 {
            add(p.x - h.sqrt());
            add(p.x + h.sqrt());
        }
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx.hypot(dy);
    if l > 1e-9 {
        // Ecken des Streifens links und rechts der Strecke, mit der Waagrechten geschnitten
        let (nx, ny) = (-dy / l * r, dx / l * r);
        let q = [(a.x + nx, a.y + ny), (b.x + nx, b.y + ny), (b.x - nx, b.y - ny), (a.x - nx, a.y - ny)];
        for i in 0..4 {
            let (p, s) = (q[i], q[(i + 1) % 4]);
            if (p.1 - c) * (s.1 - c) < 0.0 {
                add(p.0 + (s.0 - p.0) * (c - p.1) / (s.1 - p.1));
            }
        }
    }
    (hi > lo).then_some([lo, hi])
}

/// Von der Waagrechten y = `c` zwischen x0 und x1 bleibt übrig, was mindestens `gap` von allen Teilen weg liegt
fn free(parts: &[Vec<Pt>], c: f64, x0: f64, x1: f64, gap: f64) -> Vec<[f64; 2]> {
    let mut taken: Vec<[f64; 2]> = vec![];
    for p in parts {
        let n = p.len();
        if n < 2 {
            continue;
        }
        let mut cross = vec![];
        for i in 0..n {
            let (a, b) = (p[i], p[(i + 1) % n]);
            taken.extend(near(a, b, c, gap));
            if (a.y > c) != (b.y > c) {
                cross.push(a.x + (b.x - a.x) * (c - a.y) / (b.y - a.y));
            }
        }
        cross.sort_by(f64::total_cmp);
        taken.extend(cross.chunks_exact(2).map(|w| [w[0], w[1]]));
    }
    taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out = vec![];
    let mut at = x0;
    for t in taken {
        if t[0] > at {
            out.push([at, t[0].min(x1)]);
        }
        at = at.max(t[1]);
        if at >= x1 {
            break;
        }
    }
    if at < x1 {
        out.push([at, x1]);
    }
    out.retain(|s| s[1] - s[0] >= MIN_LEN);
    out
}

fn flip(p: Pt) -> Pt {
    Pt { x: p.y, y: p.x }
}

/// Stellen der Schnitte: gleichmäßig verteilt, kein Streifen breiter als `step`
fn places(from: f64, len: f64, step: f64) -> Vec<f64> {
    let n = (len / step.max(20.0) - 1e-9).ceil().max(1.0) as usize;
    (1..n).map(|i| from + len * i as f64 / n as f64).collect()
}

/// Einstich mitten im Abfall, zwei Schnitte nach außen. Ein Ende am Blechrand: Einstich nahe am Rand, dort liegt kein Teil
fn halves(s: [f64; 2], edge: [bool; 2]) -> [[f64; 2]; 2] {
    let l = s[1] - s[0];
    let at = match edge {
        [true, false] => s[0] + (l / 2.0).min(FROM_EDGE),
        [false, true] => s[1] - (l / 2.0).min(FROM_EDGE),
        _ => s[0] + l / 2.0,
    };
    [[at, s[0]], [at, s[1]]]
}

/// Schnitte in Reihenfolge: `parts` = Außenkonturen der Teile, `cut` = Schnittspalt, `bed` = Bett (Breite, Höhe)
pub fn lines(kind: Kind, parts: &[Vec<Pt>], sheet: Sheet, step: f64, cut: f64, bed: [f64; 2]) -> Vec<Line> {
    if kind == Kind::Offcut {
        return offcut(parts, sheet, step, bed);
    }
    let [x, y, w, h] = sheet;
    let gap = cut.max(0.1);
    let turned: Vec<Vec<Pt>> = parts.iter().map(|p| p.iter().map(|q| flip(*q)).collect()).collect();
    let mut out: Vec<Line> = vec![];
    let ups = if kind == Kind::Level { vec![] } else { places(x, w, step) };
    // senkrecht: als Ganzes, von Rand zu Rand
    let (lo, hi) = ((y - BEYOND).max(0.0).min(y), (y + h + BEYOND).min(bed[1]).max(y + h));
    for &c in &ups {
        for s in free(&turned, c, lo, hi, gap) {
            for [a, b] in halves(s, [s[0] <= y, s[1] >= y + h]) {
                out.push([Pt { x: c, y: a }, Pt { x: c, y: b }]);
            }
        }
    }
    if kind == Kind::Upright {
        return out;
    }
    // waagrecht: nur bis zur nächsten senkrechten Fuge, damit der Brenner keine fertige Fuge überquert (der Bogen reißt dort ab)
    let (lo, hi) = ((x - BEYOND).max(0.0).min(x), (x + w + BEYOND).min(bed[0]).max(x + w));
    for c in places(y, h, step) {
        for s in free(parts, c, lo, hi, gap) {
            let mut from = s[0];
            let mut stops: Vec<f64> = ups.iter().copied().filter(|u| *u > s[0] + 1e-6 && *u < s[1] - 1e-6).collect();
            stops.push(s[1]);
            for to in stops {
                if to - from >= MIN_LEN {
                    for [a, b] in halves([from, to], [from <= x, to >= x + w]) {
                        out.push([Pt { x: a, y: c }, Pt { x: b, y: c }]);
                    }
                }
                from = to;
            }
        }
    }
    out
}

/// Ein Schnitt neben allen Teilen, `away` mm daneben: dort, wo das größte Stück Blech übrig bleibt
fn offcut(parts: &[Vec<Pt>], sheet: Sheet, away: f64, bed: [f64; 2]) -> Vec<Line> {
    let [x, y, w, h] = sheet;
    let all: Vec<Pt> = parts.iter().flatten().copied().collect();
    if all.is_empty() {
        return vec![];
    }
    let min = |f: fn(&Pt) -> f64| all.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |f: fn(&Pt) -> f64| all.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    // (Fläche des Rests, senkrecht?, Stelle)
    let r = max(|p| p.x) + away;
    let l = min(|p| p.x) - away;
    let t = max(|p| p.y) + away;
    let b = min(|p| p.y) - away;
    let best = [((x + w - r) * h, true, r), ((l - x) * h, true, l), ((y + h - t) * w, false, t), ((b - y) * w, false, b)].into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let wide = best.0 / if best.1 { h } else { w };
    if !(wide >= MIN_LEN) {
        return vec![];
    }
    let c = best.2;
    if best.1 {
        let (lo, hi) = ((y - BEYOND).max(0.0).min(y), (y + h + BEYOND).min(bed[1]).max(y + h));
        halves([lo, hi], [true, false]).iter().map(|[a, b]| [Pt { x: c, y: *a }, Pt { x: c, y: *b }]).collect()
    } else {
        let (lo, hi) = ((x - BEYOND).max(0.0).min(x), (x + w + BEYOND).min(bed[0]).max(x + w));
        halves([lo, hi], [true, false]).iter().map(|[a, b]| [Pt { x: *a, y: c }, Pt { x: *b, y: c }]).collect()
    }
}

/// Größtes Stück, das vom Rest übrig bleibt, als Kantenlänge (Streifenbreite × Streifenhöhe)
pub fn piece(kind: Kind, sheet: Sheet, step: f64) -> [f64; 2] {
    let one = |len: f64| len / (len / step.max(20.0) - 1e-9).ceil().max(1.0);
    match kind {
        Kind::Grid => [one(sheet[2]), one(sheet[3])],
        Kind::Upright => [one(sheet[2]), sheet[3]],
        Kind::Level => [sheet[2], one(sheet[3])],
        Kind::Offcut => [0.0, 0.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Pt> {
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| Pt { x, y }).to_vec()
    }
    /// Abstand einer Stelle zum Rand der Kontur, innen negativ
    fn dist(p: &[Pt], q: Pt) -> f64 {
        let n = p.len();
        let d = (0..n)
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % n]);
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let t = (((q.x - a.x) * dx + (q.y - a.y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (q.x - a.x - dx * t).hypot(q.y - a.y - dy * t)
            })
            .fold(f64::INFINITY, f64::min);
        let poly: Vec<[f64; 2]> = p.iter().map(|q| [q.x, q.y]).collect();
        if crate::polyoffset::point_in_poly(q.x, q.y, &poly) { -d } else { d }
    }

    /// Von Hand: Teil 100–200 × 100–200 auf 400 × 300, Schnitt bei y = 150, Spalt 2 → 0–98 und 202–400
    #[test]
    fn stops_one_kerf_before_the_part() {
        let f = free(&[rect(100.0, 100.0, 200.0, 200.0)], 150.0, 0.0, 400.0, 2.0);
        assert_eq!(f, [[0.0, 98.0], [202.0, 400.0]]);
        // knapp über dem Teil (1 mm): über seine ganze Breite kein Platz, neben den Ecken √3 mm mehr
        let f = free(&[rect(100.0, 100.0, 200.0, 200.0)], 201.0, 0.0, 400.0, 2.0);
        assert!((f[0][1] - (100.0 - 3f64.sqrt())).abs() < 1e-9 && (f[1][0] - (200.0 + 3f64.sqrt())).abs() < 1e-9, "{f:?}");
        // 2 mm und mehr darüber: ein Stück
        assert_eq!(free(&[rect(100.0, 100.0, 200.0, 200.0)], 202.5, 0.0, 400.0, 2.0), [[0.0, 400.0]]);
    }

    /// Kein Schnitt kommt einem Teil näher als die Fuge, und eingestochen wird deutlich weiter weg
    #[test]
    fn never_touches_a_part() {
        let ring: Vec<Pt> = (0..90).map(|i| (i as f64 * 4f64).to_radians()).map(|a| Pt { x: 330.0 + 61.0 * a.cos(), y: 210.0 + 47.0 * a.sin() }).collect();
        let slant = [(20.0, 30.0), (150.0, 55.0), (120.0, 160.0), (60.0, 90.0)].map(|(x, y)| Pt { x, y }).to_vec();
        let parts = [rect(160.0, 20.0, 250.0, 140.0), ring, slant];
        for kind in [Kind::Grid, Kind::Upright, Kind::Level] {
            for step in [60.0, 83.0, 150.0, 1000.0] {
                let l = lines(kind, &parts, [0.0, 0.0, 420.0, 300.0], step, 1.5, [600.0, 400.0]);
                assert_eq!(l.is_empty(), step == 1000.0);
                for [a, b] in &l {
                    for i in 0..=40 {
                        let t = i as f64 / 40.0;
                        let q = Pt { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
                        for p in &parts {
                            let d = dist(p, q);
                            assert!(d >= 1.5 - 1e-6, "{kind:?} {step}: {d}");
                            if i == 0 {
                                assert!(d >= (1.5 + MIN_LEN / 2.0) * 0.5, "pierce {d}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// 400 × 300 ohne Teile, Stücke bis 150: 2 senkrechte Schnitte (je 2 Hälften), 1 waagrechter in 3 Stücken
    #[test]
    fn the_grid_does_not_cross_its_own_cuts() {
        let l = lines(Kind::Grid, &[], [0.0, 0.0, 400.0, 300.0], 150.0, 1.5, [600.0, 400.0]);
        assert_eq!(l.len(), 2 * 2 + 3 * 2);
        assert_eq!(piece(Kind::Grid, [0.0, 0.0, 400.0, 300.0], 150.0), [400.0 / 3.0, 150.0]);
        // am Bettrand (0) nicht hinaus, oben und rechts 2 mm darüber
        let hi = l.iter().flatten().map(|p| p.y).fold(0.0, f64::max);
        let lo = l.iter().flatten().map(|p| p.x.min(p.y)).fold(9.0, f64::min);
        assert_eq!((lo, hi), (0.0, 302.0));
        for [a, b] in l.iter().filter(|l| l[0].y == l[1].y) {
            assert!(!(a.x.min(b.x) < 133.3 && a.x.max(b.x) > 133.4), "{a:?} {b:?}");
        }
    }

    /// Teile links unten: rechts bleibt am meisten übrig, der Schnitt liegt 10 mm neben dem Teil
    #[test]
    fn frees_the_biggest_offcut() {
        let l = lines(Kind::Offcut, &[rect(5.0, 5.0, 120.0, 200.0)], [0.0, 0.0, 500.0, 250.0], 10.0, 1.5, [600.0, 400.0]);
        assert_eq!(l.len(), 2);
        assert!(l.iter().flatten().all(|p| p.x == 130.0));
        assert_eq!(l.iter().flatten().map(|p| p.y).fold(0.0, f64::max), 252.0);
        assert!(lines(Kind::Offcut, &[rect(2.0, 2.0, 495.0, 245.0)], [0.0, 0.0, 500.0, 250.0], 10.0, 1.5, [600.0, 400.0]).is_empty());
        assert!(lines(Kind::Offcut, &[], [0.0, 0.0, 500.0, 250.0], 10.0, 1.5, [600.0, 400.0]).is_empty());
    }
}
