//! MITTELLINIE AUS FORMEN (Befehl „Mittellinie“): aus geschlossenen Umrissen, z. B. einer ganz normalen Schrift, eine Linie
//! in der Mitte jedes Strichs – zum Fräsen „auf der Linie“ mit einem Fräser so breit wie der Strich, oder zum Gravieren.
//!
//! Die Mitte kommt aus derselben Rechnung wie V-Carve auf der Mittellinie (vcarveline.rs, mediale Achse). Für den V-Stichel
//! zählen auch die Äste in jede Ecke; ein gerader Fräser braucht sie nicht. Darum fallen hier Äste weg, die vom Abzweig aus
//! kürzer sind als die halbe Strichbreite dort (mal `keep`) – an jeder Gabelung bleibt mindestens ein Ast, und das so oft, bis keiner
//! mehr so kurz ist. Was danach nur
//! noch ein Punkt ist (runder oder eckiger i-Punkt), wird ein Punkt mit seinem Halbmesser (zum Bohren).
//! Einheit: mm. Die Konturen gelten nach der gerade/ungerade-Regel (innen liegende Umrisse sind Löcher).
#![allow(dead_code)]

use crate::polyoffset::P;
use crate::vcarveline::{medial_lines, P3};

/// Äste kürzer als so viel mal die halbe Strichbreite am Abzweig fallen weg
pub const KEEP: f64 = 1.0;

/// Ergebnis: Linien (offen oder geschlossen) und Punkte [x, y, Halbmesser]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Centre {
    pub lines: Vec<(Vec<P>, bool)>,
    pub dots: Vec<P3>,
}

fn dist(a: P3, b: P3) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn length(pts: &[P3]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

struct Net {
    nodes: Vec<P3>,
    edges: Vec<Option<(usize, usize, Vec<P3>)>>,
}

impl Net {
    fn degree(&self) -> Vec<usize> {
        let mut d = vec![0; self.nodes.len()];
        for (a, b, _) in self.edges.iter().flatten() {
            d[*a] += 1;
            d[*b] += 1;
        }
        d
    }
    /// Linien, die sich an einem Knoten ohne Abzweig treffen, zu einer verbinden
    fn merge(&mut self) {
        loop {
            let deg = self.degree();
            let mut done = true;
            for n in 0..self.nodes.len() {
                if deg[n] != 2 {
                    continue;
                }
                let at: Vec<usize> = (0..self.edges.len()).filter(|&e| matches!(&self.edges[e], Some((a, b, _)) if *a == n || *b == n)).collect();
                // ein Ring, der hier anfängt und endet, bleibt so
                if at.len() != 2 {
                    continue;
                }
                let (Some((a1, b1, p1)), Some((a2, b2, p2))) = (self.edges[at[0]].take(), self.edges[at[1]].take()) else { continue };
                // erste Linie endet in n, zweite fängt in n an
                let (s, mut first) = if b1 == n { (a1, p1) } else { (b1, p1.into_iter().rev().collect()) };
                let (e, second) = if a2 == n { (b2, p2) } else { (a2, p2.into_iter().rev().collect::<Vec<_>>()) };
                first.extend(second.into_iter().skip(1));
                self.edges[at[0]] = Some((s, e, first));
                done = false;
                break;
            }
            if done {
                return;
            }
        }
    }
    /// alle zu kurzen Eck-Äste weglassen (an einer Gabelung bleibt immer mindestens einer); false = keiner mehr
    fn prune(&mut self, keep: f64) -> bool {
        let deg = self.degree();
        // je Gabelung: (Maß, Linie) der kurzen Äste
        let mut at: std::collections::BTreeMap<usize, Vec<(f64, usize)>> = Default::default();
        for (i, e) in self.edges.iter().enumerate() {
            let Some((a, b, pts)) = e else { continue };
            if a == b {
                continue;
            }
            let (leaf, fork) = match (deg[*a], deg[*b]) {
                (1, d) if d >= 3 => (*a, *b),
                (d, 1) if d >= 3 => (*b, *a),
                _ => continue,
            };
            let r = self.nodes[fork][2];
            if r <= 0.0 {
                continue;
            }
            // so weit steht der Ast über den Kreis am Abzweig hinaus, gemessen an dessen Halbmesser
            let k = (length(pts) + self.nodes[leaf][2] - r) / r;
            if k < keep {
                at.entry(fork).or_default().push((k, i));
            }
        }
        let mut gone = false;
        for (fork, mut list) in at {
            list.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            let n = list.len().min(deg[fork] - 1);
            for (_, i) in list.into_iter().take(n) {
                self.edges[i] = None;
                gone = true;
            }
        }
        if gone {
            self.merge();
        }
        gone
    }
}

/// Mittellinie der Fläche aus `loops` (mm); None = die Rechnung ging nicht (Formen kaputt oder zu groß)
pub fn centre_lines(loops: &[Vec<P>], keep: f64) -> Option<Centre> {
    let (nodes, edges, dots) = medial_lines(loops)?;
    let mut out = Centre { dots: dots.iter().map(|&n| nodes[n]).collect(), ..Centre::default() };
    let mut net = Net { nodes, edges: edges.into_iter().map(Some).collect() };
    net.merge();
    while net.prune(keep) {}
    let deg = net.degree();
    for (a, b, pts) in net.edges.into_iter().flatten() {
        if pts.len() < 2 {
            continue;
        }
        if a == b {
            let mut ring: Vec<P> = pts.iter().map(|p| [p[0], p[1]]).collect();
            ring.pop();
            if ring.len() >= 3 {
                out.lines.push((ring, true));
            }
            continue;
        }
        // allein stehende kurze Linie, die in einer Ecke endet (eckiger Punkt) oder kürzer ist als der Strich breit (runder
        // Punkt, als Vieleck nie ganz rund): ein Punkt an der breitesten Stelle
        let top = pts.iter().copied().fold(pts[0], |m, p| if p[2] > m[2] { p } else { m });
        let lone = deg[a] == 1 && deg[b] == 1;
        let corners = pts[0][2] < top[2] * 0.5 || pts[pts.len() - 1][2] < top[2] * 0.5;
        let short = length(&pts) < top[2];
        if lone && ((corners && pts.iter().all(|p| dist(*p, top) <= top[2] * 1.5)) || short) {
            out.dots.push(top);
            continue;
        }
        out.lines.push((pts.iter().map(|p| [p[0], p[1]]).collect(), false));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }
    fn span(l: &[P]) -> [f64; 4] {
        l.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
    }

    #[test]
    fn a_bar_gives_one_line_along_its_middle() {
        // 40 × 4 mm: one straight line at y = 2, ending 2 mm before each end (the corner branches are gone)
        let c = centre_lines(&[rect(0.0, 0.0, 40.0, 4.0)], KEEP).unwrap();
        assert_eq!(c.lines.len(), 1, "{c:?}");
        assert!(c.dots.is_empty());
        let (l, closed) = &c.lines[0];
        assert!(!closed);
        let b = span(l);
        assert!((b[0] - 2.0).abs() < 0.01 && (b[2] - 38.0).abs() < 0.01, "{b:?}");
        assert!((b[1] - 2.0).abs() < 0.01 && (b[3] - 2.0).abs() < 0.01, "{b:?}");
    }

    #[test]
    fn an_l_keeps_both_legs_and_drops_the_corner() {
        // L of two 4 mm strokes: one line with a bend, no branch into the outer corner
        let l = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 4.0], [4.0, 4.0], [4.0, 30.0], [0.0, 30.0]];
        let c = centre_lines(&[l], KEEP).unwrap();
        assert_eq!(c.lines.len(), 1, "{c:?}");
        let b = span(&c.lines[0].0);
        assert!(b[2] > 27.0 && b[3] > 27.0, "{b:?}");
        assert!(b[0] > 1.5 && b[1] > 1.5, "the outer corner branch must be gone: {b:?}");
    }

    #[test]
    fn a_ring_gives_a_closed_line_and_a_square_a_dot() {
        // square ring 20 × 20 with a 4 mm wall: one closed line around the middle of the wall
        let c = centre_lines(&[rect(0.0, 0.0, 20.0, 20.0), rect(4.0, 4.0, 16.0, 16.0)], KEEP).unwrap();
        assert_eq!(c.lines.len(), 1, "{c:?}");
        assert!(c.lines[0].1);
        let b = span(&c.lines[0].0);
        assert!((b[0] - 2.0).abs() < 0.05 && (b[2] - 18.0).abs() < 0.05, "{b:?}");
        // a small square (dot of an i): one dot in the middle with half its width
        let d = centre_lines(&[rect(0.0, 0.0, 3.0, 3.0)], KEEP).unwrap();
        assert!(d.lines.is_empty(), "{d:?}");
        assert_eq!(d.dots.len(), 1);
        assert!((d.dots[0][0] - 1.5).abs() < 0.01 && (d.dots[0][1] - 1.5).abs() < 0.01 && (d.dots[0][2] - 1.5).abs() < 0.01, "{:?}", d.dots);
    }

    #[test]
    fn a_round_dot_is_one_dot() {
        // circle of 3 mm as a 40-gon: one dot of radius ~1.5 in the middle, no line
        let ring: Vec<P> = (0..40).map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 40.0;
            [10.0 + 1.5 * a.cos(), 5.0 + 1.5 * a.sin()]
        }).collect();
        let d = centre_lines(&[ring], KEEP).unwrap();
        assert!(d.lines.is_empty(), "{d:?}");
        assert_eq!(d.dots.len(), 1, "{d:?}");
        assert!((d.dots[0][0] - 10.0).abs() < 0.05 && (d.dots[0][2] - 1.5).abs() < 0.05, "{:?}", d.dots);
    }

    #[test]
    fn a_t_keeps_its_three_arms() {
        // one outline: a 4 mm bar on top of a 4 mm stem
        let outline = vec![[13.0, 0.0], [17.0, 0.0], [17.0, 26.0], [30.0, 26.0], [30.0, 30.0], [0.0, 30.0], [0.0, 26.0], [13.0, 26.0]];
        let c = centre_lines(&[outline], KEEP).unwrap();
        // three arms meet at the fork: three lines
        assert_eq!(c.lines.len(), 3, "{c:?}");
        let all: Vec<P> = c.lines.iter().flat_map(|l| l.0.clone()).collect();
        let b = span(&all);
        assert!(b[0] < 3.0 && b[2] > 27.0 && b[1] < 3.0, "{b:?}");
    }

    #[test]
    fn same_input_same_lines() {
        let l = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 4.0], [4.0, 4.0], [4.0, 30.0], [0.0, 30.0]];
        assert_eq!(centre_lines(&[l.clone()], KEEP), centre_lines(&[l], KEEP));
    }
}
