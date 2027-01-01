//! WO BLEIBT MATERIAL STEHEN? Stellen an einer Kontur, an die ein runder Fräser auf seinen Bahnen nicht herankommt:
//! Zahnlücken, schmale Schlitze und Arme, Engstellen neben einer Insel, sehr spitze Ecken.
//!
//! Die Kontur wird abgegangen; was weiter als der Fräser-Radius von jeder Bahn weg ist, bleibt stehen. Zusammenhängende
//! Stücke werden eingeordnet: In einer gewöhnlichen Ecke (ab 55°) liegt der Fräser an beiden Wänden an, das kann kein
//! runder Fräser besser und zählt nicht. Alles andere, was mehr als ein Haar übrig lässt, ist eine Stelle, auch eine
//! Kerbe oder Welle, in der er nur auf den Spitzen zu beiden Seiten aufliegt.
//! Reine Rechnung in mm, an den Bahnen ändert sie nichts.
use std::collections::HashMap;

type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Lücke, Schlitz, Arm: der Fräser ist dafür zu dick
    Narrow,
    /// spitze Ecke: je spitzer, desto mehr bleibt stehen, auch bei dünneren Fräsern
    Tip,
}

/// Ein Stück der Kontur, an dem Material stehen bleibt
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub kind: Kind,
    pub line: Vec<P>,
}
impl Spot {
    /// eine Stelle mitten darin
    pub fn at(&self) -> P {
        along(&self.line, length(&self.line) / 2.0)
    }
}

/// bis zu dieser Richtungsänderung (Ecke ab 55°) ist eine Ecke gewöhnlich
const ORDINARY: f64 = 125.0 * std::f64::consts::PI / 180.0;
/// darüber laufen die Wände fast gleich: ein Schlitz, keine Ecke
const PARALLEL: f64 = 172.0 * std::f64::consts::PI / 180.0;
/// so weit daneben (Teil der Länge des Stücks) zählt, was die Kontur dort macht …
const BESIDE: f64 = 0.35;
/// … und so weit muss sie dort auf beiden Seiten wegdrehen, damit es eine Lücke zwischen zwei Spitzen ist
const AWAY: f64 = 25.0 * std::f64::consts::PI / 180.0;

fn dist(a: P, b: P) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
/// Abstand eines Punkts von einer Strecke
fn to_line(p: P, a: P, b: P) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 1e-12 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    dist(mix(a, b, t), p)
}
fn length(l: &[P]) -> f64 {
    l.windows(2).map(|w| dist(w[0], w[1])).sum()
}
/// Punkt nach `s` mm auf einer offenen Linie (dahinter ihr Ende)
fn along(l: &[P], mut s: f64) -> P {
    for w in l.windows(2) {
        let d = dist(w[0], w[1]);
        if s <= d && d > 0.0 {
            return mix(w[0], w[1], s / d);
        }
        s -= d;
    }
    l.last().copied().unwrap_or([0.0, 0.0])
}

/// Alle Stellen, höchstens `most`. `lines` = Kontur, danach die Inseln darin (alle geschlossen); `paths` = Bahnen und ob sie
/// geschlossen sind; `r` = Radius des Fräsers; `allow` = so weit bleiben die Bahnen noch von der Kontur weg
pub fn spots(lines: &[&[P]], paths: &[(&[P], bool)], r: f64, allow: f64, most: usize) -> Vec<Spot> {
    let mut out = vec![];
    walk(lines, paths, r, allow, |s| {
        out.push(s);
        out.len() < most
    });
    out
}

/// Nur ob und wo: die erste Engstelle, sonst die erste spitze Ecke
pub fn worst(lines: &[&[P]], paths: &[(&[P], bool)], r: f64, allow: f64) -> Option<(Kind, P)> {
    let mut got: Option<(Kind, P)> = None;
    walk(lines, paths, r, allow, |s| {
        if got.is_none() || s.kind == Kind::Narrow {
            got = Some((s.kind, s.at()));
        }
        s.kind != Kind::Narrow
    });
    got
}

/// `found` bekommt jede Stelle; false = genug
fn walk(lines: &[&[P]], paths: &[(&[P], bool)], r: f64, allow: f64, mut found: impl FnMut(Spot) -> bool) {
    let Some(first) = paths.iter().find_map(|p| p.0.first()).filter(|_| r > 0.0) else { return };
    let r = r + allow.max(0.0);
    // so genau gilt „der Fräser war da“ (Bahnen und Bögen sind auf Hundertstel genau)
    let slack = (0.1 * r + 0.02).min(0.15);
    let near = Near::of(paths, r + slack);
    for (k, l) in lines.iter().enumerate() {
        let area = area(l);
        if l.len() < 3 || area.abs() < 1e-9 {
            continue;
        }
        // läuft der Fräser innen an dieser Linie entlang? (an Inseln immer außen)
        let inside = k == 0 && inside_of(*first, l);
        // Was hinter einer anderen Wand liegt, ist kein Rand der Fläche (Insel ragt hinaus oder in eine andere)
        let edge = |p: P| match lines.len() {
            1 => true,
            _ if k == 0 => !lines[1..].iter().any(|i| inside_of(p, i)),
            _ => inside_of(p, lines[0]) && !lines.iter().enumerate().any(|(o, i)| o > 0 && o != k && inside_of(p, i)),
        };
        let c = Cutter { near: &near, r, slack, turn: if inside == (area > 0.0) { 1.0 } else { -1.0 } };
        for (run, before, after) in runs(l, &c, edge) {
            if let Some(kind) = c.judge(&run, &before, &after) {
                if !found(Spot { kind, line: run }) {
                    return;
                }
            }
        }
    }
}

/// Zusammenhängende Stücke der geschlossenen Linie `l`, an die der Fräser nicht herankommt, mit einem Stück Kontur davor und
/// dahinter (jeweils vom Ende des Stücks weg)
fn runs(l: &[P], c: &Cutter, edge: impl Fn(P) -> bool) -> Vec<(Vec<P>, Vec<P>, Vec<P>)> {
    let there = |p: P| c.near.within(p, c.r + c.slack) || !edge(p);
    // zwischen den Ecken alle `step` mm nachsehen; Punkte, die dicht hinter einem erreichten liegen, nicht
    let (step, skip) = ((c.r / 2.0).max(0.1), (0.1 * c.r).min(0.2));
    let parts_of = |len: f64| (len / step).floor() as usize + 1;
    // anfangen, wo der Fräser war, sonst läge ein Stück über dem Anfang (in einem Rechteck kommt er an keine der Ecken)
    let first = (0..l.len()).find_map(|i| {
        let (a, b) = (l[i], l[(i + 1) % l.len()]);
        let parts = parts_of(dist(a, b));
        (0..parts).map(|k| mix(a, b, k as f64 / parts as f64)).find(|&p| there(p)).map(|p| (i, p))
    });
    let Some((i, p)) = first else {
        // nirgends: die ganze Linie
        return vec![(l.iter().chain(&l[..1]).copied().collect(), vec![], vec![])];
    };
    let l: Vec<P> = std::iter::once(p).chain(l[i + 1..].iter().copied()).chain(l[..=i].iter().copied()).collect();
    let n = l.len();
    // Grenze zwischen „war da“ und „kommt nicht hin“
    let border = |mut ok: P, mut no: P| {
        for _ in 0..8 {
            let m = mix(ok, no, 0.5);
            if there(m) { ok = m } else { no = m }
        }
        no
    };
    // von `p` auf der Strecke `i` aus weiter, vorwärts oder rückwärts
    let on = |p: P, i: usize, ahead: bool, far: f64| {
        let (mut out, mut gone) = (vec![p], 0.0);
        for k in 0..n {
            let q = l[if ahead { (i + 1 + k) % n } else { (i + n - k) % n }];
            gone += dist(out[out.len() - 1], q);
            out.push(q);
            if gone >= far {
                break;
            }
        }
        out
    };
    let (mut out, mut lines, mut run, mut from) = (vec![], vec![], Vec::<P>::new(), 0);
    let (mut ok, mut since) = (p, 0.0);
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let len = dist(a, b);
        let parts = parts_of(len);
        for k in 1..=parts {
            let p = if k == parts { b } else { mix(a, b, k as f64 / parts as f64) };
            since += len / parts as f64;
            if run.is_empty() && since < skip && i + 1 < n {
                continue;
            }
            if !there(p) {
                if run.is_empty() {
                    run.push(border(ok, p));
                    from = i;
                }
                run.push(p);
            } else {
                if let Some(&last) = run.last() {
                    run.push(border(p, last));
                    let far = BESIDE * length(&run);
                    out.push((on(run[0], from, false, far), on(run[run.len() - 1], i, true, far)));
                    lines.push(std::mem::take(&mut run));
                }
                (ok, since) = (p, 0.0);
            }
        }
    }
    lines.into_iter().zip(out).map(|(l, (b, a))| (l, b, a)).collect()
}

struct Cutter<'a> {
    near: &'a Near,
    r: f64,
    slack: f64,
    /// +1: eine Linkskurve der Kontur ist für den Fräser eine Ecke, in die er hinein muss
    turn: f64,
}
impl Cutter<'_> {
    /// Ist das eine Stelle, die man wissen muss?
    fn judge(&self, run: &[P], before: &[P], after: &[P]) -> Option<Kind> {
        let (r, len) = (self.r, length(run));
        // so viel darf übrig bleiben (mm)
        let hair = (0.45 * r).min(0.6).max(2.0 * self.slack);
        let over = |left: f64| {
            let by = run.len() / 200 + 1;
            run.iter().step_by(by).any(|&p| !self.near.within(p, r + left))
        };
        if !over(hair) {
            return None;
        }
        let wedge = self.wedge(run);
        let phi: f64 = wedge.unwrap_or_else(|| self.turns(run, len).iter().sum());
        // so weit vor der Berührung zählt die Wand schon als erreicht
        let trim = 2.0 * (2.0 * r * self.slack).sqrt();
        // Liegt der Fräser an beiden Wänden an, ist die Kontur dazwischen nie kürzer als sein Bogen. Ist sie es doch, sitzt er
        // auf Spitzen auf: kleine Zacken und Lücken, in die er gar nicht erst hineinkommt
        if phi > 0.0 && phi <= ORDINARY && len >= 0.9 * (phi * r - trim) && !self.between(run, len, before, after) {
            return over(r * (1.0 / (phi / 2.0).cos() - 1.0) + hair).then_some(Kind::Narrow);
        }
        let sharp = phi > ORDINARY && phi < PARALLEL && len >= 0.8 * (2.0 * r * (phi / 2.0).tan() - trim) && (wedge.is_some() || self.cusp(run, phi));
        Some(if sharp { Kind::Tip } else { Kind::Narrow })
    }

    /// Dreht die Kontur gleich neben der Stelle auf beiden Seiten vom Fräser weg? Dann liegt er zwischen zwei Spitzen auf
    /// (Zähne, Wellen), statt in der Ecke einer Fläche
    fn between(&self, run: &[P], len: f64, before: &[P], after: &[P]) -> bool {
        let far = BESIDE * len;
        let cut = |l: &[P]| -> Vec<P> {
            // nur bis `far`
            let (mut out, mut gone) = (vec![], 0.0);
            for w in l.windows(2) {
                let d = dist(w[0], w[1]);
                if gone + d >= far {
                    out.push(mix(w[0], w[1], if d > 0.0 { (far - gone) / d } else { 0.0 }));
                    break;
                }
                gone += d;
                out.push(w[1]);
            }
            out
        };
        let (b, a) = (cut(before), cut(after));
        let all: Vec<P> = b.iter().rev().chain(run).chain(&a).copied().collect();
        let turns = self.turns(&all, length(&all));
        // das Stück, das am meisten um den Fräser herum dreht; davor und dahinter dreht es weg
        let (mut best, mut sum, mut low) = (f64::MIN, 0.0, 0.0f64);
        let (mut left, mut top) = (0.0, 0.0);
        for t in turns {
            low = low.min(sum);
            sum += t;
            if sum - low > best {
                (best, left, top) = (sum - low, -low, sum);
            }
        }
        left >= AWAY && top - sum >= AWAY
    }

    /// Wie weit dreht die Kontur von Schritt zu Schritt (Bogenmaß)? Positiv = um den Fräser herum. Gemessen in langen
    /// Schritten, damit eine zittrige Linie (nachgezeichnetes Bild) nicht jede Ecke schärfer macht
    fn turns(&self, run: &[P], len: f64) -> Vec<f64> {
        let steps = (len / (0.35 * self.r)).ceil().clamp(12.0, 200.0) as usize;
        let (mut pts, mut i, mut gone) = (Vec::with_capacity(steps + 1), 0, 0.0);
        for k in 0..=steps {
            let s = len * k as f64 / steps as f64;
            while i + 2 < run.len() && gone + dist(run[i], run[i + 1]) < s {
                gone += dist(run[i], run[i + 1]);
                i += 1;
            }
            let d = dist(run[i], run[i + 1]);
            pts.push(mix(run[i], run[i + 1], if d > 0.0 { ((s - gone) / d).clamp(0.0, 1.0) } else { 0.0 }));
        }
        let dirs: Vec<P> = pts.windows(2).map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]]).filter(|d| d[0].hypot(d[1]) > 1e-9).collect();
        let turn = |a: P, b: P| {
            let t = self.corner([0.0, 0.0], a, [a[0] + b[0], a[1] + b[1]]);
            // genau umgekehrt: das Ende eines hauchdünnen Schlitzes
            if t < -3.1 { -t } else { t }
        };
        dirs.windows(2).map(|w| turn(w[0], w[1])).collect()
    }

    /// Zwei gerade Wände bis zu einer Spitze: wie weit dreht die Kontur dort? So stört auch eine zittrige Linie nicht.
    /// Eine Zahnlücke hat unten einen Boden, eine Welle runde Wände: None
    fn wedge(&self, run: &[P]) -> Option<f64> {
        let (k, a, b) = (top(run), run[0], run[run.len() - 1]);
        let off = (0.12 * self.r).clamp(self.slack, 0.3);
        let straight = run[..=k].iter().all(|&p| to_line(p, a, run[k]) <= off) && run[k..].iter().all(|&p| to_line(p, run[k], b) <= off);
        straight.then(|| self.corner(a, run[k], b)).filter(|t| *t > 0.0)
    }

    /// Gebogene Wände (Herz), die in einer Spitze zusammenlaufen: dreht die Kontur fast alles genau dort?
    fn cusp(&self, run: &[P], phi: f64) -> bool {
        let (k, w) = (top(run), (0.2 * self.r).min(0.3));
        let back: Vec<P> = run[..=k].iter().rev().copied().collect();
        self.corner(along(&back, w), run[k], along(&run[k..], w)) > 0.75 * phi
    }

    /// Richtungsänderung in `b` auf dem Weg a → b → c, positiv = um den Fräser herum
    fn corner(&self, a: P, b: P, c: P) -> f64 {
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        self.turn * (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1])
    }
}

/// Der Punkt des Stücks, der am weitesten von der Linie zwischen seinen Enden weg ist
fn top(run: &[P]) -> usize {
    let (a, b) = (run[0], run[run.len() - 1]);
    let high = |p: P| ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])).abs();
    (0..run.len()).max_by(|&i, &j| high(run[i]).total_cmp(&high(run[j]))).unwrap_or(0)
}

fn area(l: &[P]) -> f64 {
    (0..l.len()).map(|i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2.0
}
fn inside_of(p: P, l: &[P]) -> bool {
    (0..l.len()).filter(|&i| { let (a, b) = (l[i], l[(i + 1) % l.len()]); (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] }).count() % 2 == 1
}

/// Bahnen in einem Gitter: liegt eine davon höchstens so weit weg?
struct Near {
    cell: f64,
    grid: HashMap<(i64, i64), Vec<(P, P)>>,
}
impl Near {
    fn key(&self, p: P) -> (i64, i64) {
        ((p[0] / self.cell).floor() as i64, (p[1] / self.cell).floor() as i64)
    }
    fn of(paths: &[(&[P], bool)], cell: f64) -> Near {
        let mut n = Near { cell, grid: HashMap::new() };
        for (l, closed) in paths {
            // an Inseln sind es offene Stücke: zwischen Ende und Anfang fährt der Fräser nicht
            for i in 0..if *closed { l.len() } else { l.len().saturating_sub(1) } {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                // lange Strecken in Stücken eintragen: eine schräge läge sonst in jedem Feld ihres ganzen Rechtecks
                let parts = (dist(a, b) / cell).ceil().max(1.0) as usize;
                for k in 0..parts {
                    let (a, b) = (mix(a, b, k as f64 / parts as f64), mix(a, b, (k + 1) as f64 / parts as f64));
                    let (lo, hi) = (n.key([a[0].min(b[0]), a[1].min(b[1])]), n.key([a[0].max(b[0]), a[1].max(b[1])]));
                    for x in lo.0..=hi.0 {
                        for y in lo.1..=hi.1 {
                            n.grid.entry((x, y)).or_default().push((a, b));
                        }
                    }
                }
            }
        }
        n
    }
    fn within(&self, p: P, far: f64) -> bool {
        let close = |(a, b): &(P, P)| to_line(p, *a, *b) <= far;
        let (kx, ky) = self.key(p);
        let m = (far / self.cell).ceil() as i64;
        // das eigene Feld zuerst: meist ist es schon das
        let at = |x: i64, y: i64| self.grid.get(&(x, y)).is_some_and(|v| v.iter().any(close));
        at(kx, ky) || (kx - m..=kx + m).any(|x| (ky - m..=ky + m).any(|y| (x, y) != (kx, ky) && at(x, y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyoffset::offset_polygon;

    /// how many narrow places and sharp corners a cutter of this diameter leaves
    fn found(pts: &[P], outside: bool, d: f64) -> (usize, usize) {
        let loops = offset_polygon(pts, if outside { d / 2.0 } else { -d / 2.0 }, 0.01);
        assert!(!loops.is_empty());
        let paths: Vec<(&[P], bool)> = loops.iter().map(|l| (l.as_slice(), true)).collect();
        let list = spots(&[pts], &paths, d / 2.0, 0.0, 1000);
        let n = |k: Kind| list.iter().filter(|s| s.kind == k).count();
        // the short question gives the same answer
        let short = worst(&[pts], &paths, d / 2.0, 0.0).map(|w| w.0);
        assert_eq!(short, if n(Kind::Narrow) > 0 { Some(Kind::Narrow) } else if n(Kind::Tip) > 0 { Some(Kind::Tip) } else { None });
        (n(Kind::Narrow), n(Kind::Tip))
    }
    /// gear: gap between the teeth `top` wide outside and `root` at the bottom, `deep` mm deep
    fn gear(n: usize, r: f64, top: f64, root: f64, deep: f64) -> Vec<P> {
        let at = |r: f64, a: f64, o: f64| [200.0 + r * (a + o / r).cos(), 200.0 + r * (a + o / r).sin()];
        (0..n).flat_map(|i| {
            let a = i as f64 * std::f64::consts::TAU / n as f64;
            [at(r + deep, a, -top / 2.0), at(r, a, -root / 2.0), at(r, a, root / 2.0), at(r + deep, a, top / 2.0)]
        }).collect()
    }
    fn wave(high: f64) -> Vec<P> {
        (0..4000).map(|i| { let t = i as f64 * std::f64::consts::TAU / 4000.0; let r = 150.0 + high * (90.0 * t).sin(); [r * t.cos(), r * t.sin()] }).collect()
    }
    fn rounded(pts: &[P], q: f64) -> Vec<P> {
        offset_polygon(&offset_polygon(pts, -q, 0.002)[0], q, 0.002).remove(0)
    }
    const RECT: [P; 4] = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];
    const TRI: [P; 3] = [[0.0, 0.0], [60.0, 0.0], [30.0, 51.96]];

    #[test]
    fn ordinary_corners_are_not_reported() {
        let hexagon: Vec<P> = (0..6).map(|i| { let a = f64::from(i) * std::f64::consts::PI / 3.0; [30.0 * a.cos(), 30.0 * a.sin()] }).collect();
        let l = [[0.0, 0.0], [60.0, 0.0], [60.0, 20.0], [20.0, 20.0], [20.0, 60.0], [0.0, 60.0]];
        // finger joint: gap 15 mm wide and 10 mm deep
        let fingers = [[0.0, 0.0], [100.0, 0.0], [100.0, 40.0], [85.0, 40.0], [85.0, 30.0], [70.0, 30.0], [70.0, 40.0], [0.0, 40.0]];
        for d in [0.5, 1.0, 3.0, 6.0, 12.0] {
            for out in [true, false] {
                for pts in [&RECT[..], &TRI, &hexagon, &l] {
                    assert_eq!(found(pts, out, d), (0, 0), "Ø {d} {out} {pts:?}");
                }
                for q in [0.2, 1.0, 3.0, 5.0] {
                    assert_eq!(found(&rounded(&RECT, q), out, d), (0, 0), "Ø {d} {out} round {q}");
                    assert_eq!(found(&rounded(&TRI, q), out, d), (0, 0), "Ø {d} {out} round {q}");
                }
            }
            assert_eq!(found(&fingers, true, d), (0, 0), "Ø {d}");
        }
    }

    #[test]
    fn gaps_between_teeth_are_found_until_the_cutter_fits() {
        let (small, big) = (gear(40, 46.0, 3.6, 1.3, 3.4), gear(20, 60.0, 9.4, 5.0, 9.0));
        for (d, a, b) in [(1.0, 0, 0), (1.5, 0, 0), (3.0, 40, 0), (4.0, 40, 0), (6.0, 40, 0), (8.0, 40, 20), (12.0, 40, 20)] {
            assert_eq!(found(&small, true, d), (a, 0), "Ø {d}");
            assert_eq!(found(&big, true, d), (b, 0), "Ø {d}");
            // turned, moved and drawn the other way round
            let other: Vec<P> = big.iter().rev().map(|p| [0.8 * p[0] - 0.6 * p[1] + 500.0, 0.6 * p[0] + 0.8 * p[1]]).collect();
            assert_eq!(found(&other, true, d), (b, 0), "Ø {d}");
        }
        // it lies in the gap: between the bottom and the tips of the teeth
        let loops = offset_polygon(&small, 2.0, 0.01);
        let paths: Vec<(&[P], bool)> = loops.iter().map(|l| (l.as_slice(), true)).collect();
        for s in spots(&[&small], &paths, 2.0, 0.0, 1000) {
            assert!(s.line.iter().chain([&s.at()]).all(|p| (45.9..49.5).contains(&dist(*p, [200.0, 200.0]))), "{:?}", s.line);
        }
        assert_eq!(spots(&[&small], &paths, 2.0, 0.0, 7).len(), 7);
    }

    #[test]
    fn waves_and_notches_the_cutter_only_bridges() {
        // 90 waves, 10.5 mm apart: 1 mm high any cutter follows well enough, 8 mm from top to bottom is another thing
        for d in [3.0, 6.0, 8.0, 12.0] {
            let n = |high: f64| found(&wave(high), true, d);
            assert_eq!(n(0.5), (0, 0), "Ø {d}");
            assert_eq!(n(4.0), (if d > 3.0 { 90 } else { 0 }, 0), "Ø {d}");
        }
        // notch 5 mm wide, 2 mm and 30 mm deep
        for deep in [2.0, 30.0] {
            let x = 80.0 - deep;
            let pts = [[0.0, 0.0], [80.0, 0.0], [80.0, 17.0], [x, 17.0], [x, 22.0], [80.0, 22.0], [80.0, 40.0], [0.0, 40.0]];
            assert_eq!((found(&pts, true, 4.0), found(&pts, true, 6.0)), ((0, 0), (1, 0)), "{deep}");
        }
        // two rooms joined by a neck 5 mm wide: 6 mm does not get through
        let neck = [[0.0, 0.0], [30.0, 0.0], [30.0, 12.0], [50.0, 12.0], [50.0, 0.0], [80.0, 0.0], [80.0, 30.0], [50.0, 30.0], [50.0, 17.0], [30.0, 17.0], [30.0, 30.0], [0.0, 30.0]];
        assert_eq!((found(&neck, false, 4.0), found(&neck, false, 6.0)), ((0, 0), (2, 0)));
    }

    #[test]
    fn sharp_points_are_something_else() {
        let star: Vec<P> = (0..10).map(|i| { let (a, r) = (f64::from(i) * std::f64::consts::PI / 5.0, if i % 2 == 0 { 50.0 } else { 20.0 }); [r * a.sin(), r * a.cos()] }).collect();
        for d in [0.5, 1.0, 3.0, 8.0] {
            assert_eq!(found(&star, false, d), (0, 5), "Ø {d}");
            assert_eq!(found(&star, true, d), (0, 0), "Ø {d}");
            assert_eq!(found(&[[0.0, 0.0], [120.0, 0.0], [0.0, 30.0]], false, d), (0, 1), "Ø {d}");
        }
        // the notch of a heart has curved walls
        let heart: Vec<P> = (0..400).map(|i| { let t = f64::from(i) * std::f64::consts::TAU / 400.0; [48.0 * t.sin().powi(3), 39.0 * t.cos() - 15.0 * (2.0 * t).cos() - 6.0 * (3.0 * t).cos() - 3.0 * (4.0 * t).cos()] }).collect();
        for d in [1.0, 2.0, 3.0, 4.0] {
            assert_eq!(found(&heart, true, d), (0, 1), "Ø {d}");
        }
    }

    #[test]
    fn a_shaky_outline_stays_what_it_is() {
        // traced picture: every point a few hundredths off
        let shaky = |pts: &[P]| -> Vec<P> {
            let n = pts.len();
            (0..n).flat_map(|i| { let (a, b) = (pts[i], pts[(i + 1) % n]); let parts = (dist(a, b) / 0.5).ceil().max(1.0) as usize; (0..parts).map(move |k| mix(a, b, k as f64 / parts as f64)) })
                .enumerate()
                .map(|(i, p)| { let k = i as f64; [p[0] + 0.04 * (k * 12.9898).sin(), p[1] + 0.04 * (k * 78.233).sin()] })
                .collect()
        };
        for d in [3.0, 6.0] {
            assert_eq!(found(&shaky(&RECT), false, d), (0, 0), "Ø {d}");
            assert_eq!(found(&shaky(&TRI), false, d), (0, 0), "Ø {d}");
            assert_eq!(found(&shaky(&gear(40, 46.0, 3.6, 1.3, 3.4)), true, d), (40, 0), "Ø {d}");
        }
    }

    #[test]
    fn nothing_to_look_at() {
        assert!(spots(&[&RECT], &[], 3.0, 0.0, 10).is_empty());
        assert!(spots(&[], &[(&RECT, true)], 3.0, 0.0, 10).is_empty());
        assert!(spots(&[&RECT], &[(&RECT, true)], 0.0, 0.0, 10).is_empty());
        // a path far away: the whole outline is one place
        let far = [[500.0, 500.0], [510.0, 500.0], [510.0, 510.0]];
        assert_eq!(spots(&[&RECT], &[(&far, true)], 3.0, 0.0, 10).len(), 1);
        assert_eq!(spots(&[&RECT, &[[1.0, 1.0], [1.0, 1.0]]], &[(&[[30.0, 20.0]], false)], 3.0, 0.0, 10).len(), 1);
    }
}
