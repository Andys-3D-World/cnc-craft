//! WEITERE SPIELBRETTER (zu gameboard.rs): kleine Mühle, Fuchs und Gänse, Go auf 9 und 13 Linien, Reversi und Mancala.
//! Alles alte, freie Spiele. Go beginnt mit leerem Brett, deshalb liegen die Steine dort in Stapeln neben dem Brett; bei Reversi
//! ist jeder Stein auf einer Seite graviert und lässt sich umdrehen. Mancala besteht aus gelochten Schichten auf einem Boden.
use crate::flatkit::{area_of, circle, cut, round_rect, XY};
use crate::kit::{plate, Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;

pub const GAMES: [&str; 6] = ["morris3", "fox", "go9", "go13", "reversi", "mancala"];

/// Kante des Bretts, Rand, Dicke, Fräser und Schichten (Mancala)
pub struct Base {
    pub s: f64,
    pub m: f64,
    pub t: f64,
    pub radius: f64,
    pub tool: f64,
    pub layers: usize,
}
#[derive(Default)]
pub struct More {
    pub marks: Multi,
    pub lines: Vec<ScoreLine>,
    pub rest: Vec<Piece>,
    pub cell: f64,
    pub man: f64,
    /// Steine der hellen und der dunklen Seite (Reversi, Mancala: alle zusammen und 0)
    pub count: [usize; 2],
    /// nicht quadratisches Brett: seine Teile (das oberste zuerst) statt des Bretts von gameboard.rs
    pub own: Vec<Piece>,
}

fn line(a: XY, b: XY) -> ScoreLine {
    ScoreLine { pts: vec![a, b], closed: false }
}
/// Fuchs und Gänse: 33 Punkte in Kreuzform
fn in_cross(x: i32, y: i32) -> bool {
    (0..7).contains(&x) && (0..7).contains(&y) && ((2..=4).contains(&x) || (2..=4).contains(&y))
}
/// Linien eines Punktegitters; `diag`: an welchen Punkten auch Schrägen losgehen. Gerade Stücke werden zusammengefasst,
/// damit nichts doppelt geritzt wird
fn grid_lines(n: i32, has: &dyn Fn(i32, i32) -> bool, diag: &dyn Fn(i32, i32) -> bool, at: &dyn Fn(i32, i32) -> XY) -> Vec<ScoreLine> {
    let mut out = vec![];
    for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
        let slanted = dx * dy != 0;
        let step = |x: i32, y: i32| has(x, y) && has(x + dx, y + dy) && (!slanted || diag(x, y));
        for y in 0..n {
            for x in 0..n {
                if !step(x, y) || step(x - dx, y - dy) {
                    continue;
                }
                let (mut a, mut b) = (x, y);
                while step(a, b) {
                    (a, b) = (a + dx, b + dy);
                }
                out.push(line(at(x, y), at(a, b)));
            }
        }
    }
    out
}

/// `men(Durchmesser, helle Plätze, dunkle Plätze, Höhe)` baut die beiden Sorten Steine (gameboard.rs)
pub fn more(game: &str, b: &Base, men: &dyn Fn(f64, &[[f64; 3]], &[[f64; 3]]) -> Result<Vec<Piece>, String>) -> Result<More, String> {
    let (s, m, t) = (b.s, b.m, b.t);
    let f = s - 2.0 * m;
    let mut out = More::default();
    let on = |q: XY| [q[0], q[1], t];
    match game {
        "morris3" => {
            let c = f / 2.6;
            let at = |x: i32, y: i32| [s / 2.0 + (x - 1) as f64 * c, s / 2.0 + (y - 1) as f64 * c];
            // die Schrägen gehen durch die Mitte
            out.lines = grid_lines(3, &|x, y| (0..3).contains(&x) && (0..3).contains(&y), &|_, _| true, &at);
            out.lines.retain(|l| {
                let d = (l.pts[1][0] - l.pts[0][0]).hypot(l.pts[1][1] - l.pts[0][1]);
                d > 1.9 * c
            });
            out.marks = (0..9).flat_map(|i| area_of(circle(at(i % 3, i / 3), (c * 0.05).max(1.5)))).collect();
            (out.cell, out.man, out.count) = (c, c * 0.5, [3, 3]);
            out.rest = men(out.man, &[on(at(0, 0)), on(at(1, 1)), on(at(2, 1))], &[on(at(2, 2)), on(at(0, 2)), on(at(1, 0))])?;
        }
        "fox" => {
            let c = f / 7.0;
            let at = |x: i32, y: i32| [m + (x as f64 + 0.5) * c, m + (y as f64 + 0.5) * c];
            out.lines = grid_lines(7, &in_cross, &|x, y| (x + y) % 2 == 0, &at);
            let all: Vec<(i32, i32)> = (0..7).flat_map(|y| (0..7).map(move |x| (x, y))).filter(|q| in_cross(q.0, q.1)).collect();
            out.marks = all.iter().flat_map(|q| area_of(circle(at(q.0, q.1), (c * 0.09).max(1.5)))).collect();
            // 13 Gänse oben, der Fuchs in der Mitte
            let geese: Vec<[f64; 3]> = all.iter().filter(|q| q.1 >= 4).map(|q| on(at(q.0, q.1))).collect();
            (out.cell, out.man, out.count) = (c, c * 0.72, [geese.len(), 1]);
            out.rest = men(out.man, &geese, &[on(at(3, 3))])?;
        }
        "go9" | "go13" => {
            let n = if game == "go9" { 9 } else { 13 };
            let c = f / n as f64;
            let at = |x: i32, y: i32| [m + (x as f64 + 0.5) * c, m + (y as f64 + 0.5) * c];
            for k in 0..n {
                out.lines.push(line(at(0, k), at(n - 1, k)));
                out.lines.push(line(at(k, 0), at(k, n - 1)));
            }
            let (a, z) = if n == 9 { (2, 6) } else { (3, 9) };
            out.marks = [(a, a), (z, a), (a, z), (z, z), (n / 2, n / 2)].iter().flat_map(|q| area_of(circle(at(q.0, q.1), (c * 0.1).max(1.2)))).collect();
            let d = c * 0.88;
            let all = (n * n) as usize;
            // eine Seite fängt an und braucht einen Stein mehr; Stapel zu höchstens zwölf neben dem Brett
            let pile = |many: usize, x: f64| -> Vec<[f64; 3]> { (0..many).map(|i| [x, m + (i / 12) as f64 * (d + 5.0) + d / 2.0, (i % 12) as f64 * t]).collect() };
            (out.cell, out.man, out.count) = (c, d, [all / 2, all - all / 2]);
            out.rest = men(d, &pile(all / 2, -d / 2.0 - 10.0), &pile(all - all / 2, s + d / 2.0 + 10.0))?;
        }
        "reversi" => {
            let c = f / 8.0;
            for k in 0..=8 {
                let q = m + k as f64 * c;
                out.lines.push(line([m, q], [m + f, q]));
                out.lines.push(line([q, m], [q, m + f]));
            }
            let d = c * 0.8;
            let disc = area_of(circle([d / 2.0, d / 2.0], d / 2.0));
            let mark = cut(area_of(circle([d / 2.0, d / 2.0], d * 0.40)), &[area_of(circle([d / 2.0, d / 2.0], d * 0.32))])?.into_iter().chain(area_of(circle([d / 2.0, d / 2.0], d * 0.24))).collect();
            // vier liegen schon in der Mitte, zwei davon umgedreht; der Rest in Stapeln daneben
            let up = |q: XY, z: f64| Place::flat([q[0] - d / 2.0, q[1] - d / 2.0, z]);
            let down = |q: XY| Place { o: [q[0] + d / 2.0, q[1] - d / 2.0, 2.0 * t], u: [-1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0] };
            let mid = |i: f64, j: f64| [s / 2.0 + i * c, s / 2.0 + j * c];
            let mut at = vec![up(mid(-0.5, -0.5), t), up(mid(0.5, 0.5), t), down(mid(0.5, -0.5)), down(mid(-0.5, 0.5))];
            at.extend((0..60).map(|i| up([if i < 30 { -d / 2.0 - 10.0 } else { s + d / 2.0 + 10.0 }, m + ((i % 30) / 10) as f64 * (d + 5.0) + d / 2.0], (i % 10) as f64 * t)));
            (out.cell, out.man, out.count) = (c, d, [64, 0]);
            out.rest = vec![Piece { marks: mark, ..Piece::new("gameTurn", disc, at) }];
        }
        _ => {
            // Mancala: zwei Reihen zu sechs Mulden, links und rechts eine große; das Brett ist so breit wie `s`
            let g = (s * 0.018).max(4.0).max(b.tool);
            let d = (s - 2.0 * m - 7.0 * g) / 8.0;
            let h = 2.0 * m + 2.0 * d + g;
            let body = || area_of(round_rect(0.0, 0.0, s, h, b.radius.min(m)));
            let mut holes: Vec<Multi> = vec![];
            for j in 0..2 {
                for i in 0..6 {
                    holes.push(area_of(circle([m + d + g + (d + g) * i as f64 + d / 2.0, m + (d + g) * j as f64 + d / 2.0], d / 2.0)));
                }
            }
            for x in [m, s - m - d] {
                holes.push(area_of(round_rect(x, m, x + d, h - m, d / 2.0)));
            }
            let n = b.layers.clamp(1, 8);
            let top = plate(body(), &holes)?;
            out.own = vec![
                Piece::new("gameHoles", top, (0..n).map(|k| Place::flat([0.0, 0.0, t * (k + 1) as f64])).collect()),
                Piece::new("gameBase", body(), vec![Place::flat([0.0; 3])]),
            ];
            (out.cell, out.man, out.count) = (d + g, d, [48, 0]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Base {
        Base { s: 300.0, m: 24.0, t: 4.0, radius: 8.0, tool: 0.0, layers: 3 }
    }
    fn men(d: f64, a: &[[f64; 3]], b: &[[f64; 3]]) -> Result<Vec<Piece>, String> {
        let at = |p: &[[f64; 3]]| p.iter().map(|q| Place::flat([q[0] - d / 2.0, q[1] - d / 2.0, q[2]])).collect::<Vec<_>>();
        Ok(vec![Piece::new("gameLight", area_of(circle([d / 2.0, d / 2.0], d / 2.0)), at(a)), Piece::new("gameDark", area_of(circle([d / 2.0, d / 2.0], d / 2.0)), at(b))])
    }
    /// numbers from the rules and the number of lines, counted by hand
    #[test]
    fn boards_have_the_right_points_and_lines() {
        let f = more("fox", &base(), &men).unwrap();
        assert_eq!((f.marks.len(), f.count), (33, [13, 1]));
        // 7 Waagerechte, 7 Senkrechte; Schrägen je Richtung: 2 lange (eine davon durch die Mitte) und die kurzen in den Armen
        let straight = f.lines.iter().filter(|l| l.pts[0][0] == l.pts[1][0] || l.pts[0][1] == l.pts[1][1]).count();
        assert_eq!(straight, 14);
        // nichts liegt doppelt: jedes Stück zwischen zwei Nachbarn kommt genau einmal vor
        let c = f.cell;
        let mut seen = std::collections::HashSet::new();
        for l in &f.lines {
            let d = [l.pts[1][0] - l.pts[0][0], l.pts[1][1] - l.pts[0][1]];
            let n = (d[0].abs().max(d[1].abs()) / c).round() as usize;
            for k in 0..n {
                let q = |u: f64| [((l.pts[0][0] + d[0] * u / n as f64) * 10.0).round() as i64, ((l.pts[0][1] + d[1] * u / n as f64) * 10.0).round() as i64];
                let mut e = [q(k as f64), q(k as f64 + 1.0)];
                e.sort();
                assert!(seen.insert(e));
            }
        }
        let m = more("morris3", &base(), &men).unwrap();
        // Quadrat, Kreuz und zwei Schrägen
        assert_eq!((m.lines.len(), m.marks.len(), m.count), (8, 9, [3, 3]));
        let g = more("go9", &base(), &men).unwrap();
        assert_eq!((g.lines.len(), g.marks.len(), g.count), (18, 5, [40, 41]));
        assert_eq!(more("go13", &base(), &men).unwrap().count, [84, 85]);
        assert_eq!(more("reversi", &base(), &men).unwrap().rest[0].at.len(), 64);
        let k = more("mancala", &base(), &men).unwrap();
        assert_eq!((k.own.len(), k.own[0].area[0].len(), k.own[0].at.len()), (2, 15, 3));
    }
}
