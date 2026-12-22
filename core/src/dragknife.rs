// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Andreas Piaszek (Andys 3D World)
//! Schleppmesser an der Fräse: ein Messer, das frei in seiner Halterung dreht. Die Klingenspitze läuft hinter der Achse
//! der Spindel her (Abstand `off`), deshalb fährt die Achse der Linie um `off` voraus. An einer Ecke dreht die Klinge auf
//! der Stelle: Achse ein Stück hoch (Spitze nur noch `lift` tief), im Bogen um die Eckspitze, wieder hinunter.
//! Die Spindel bleibt immer aus – darum kümmert sich millgcode.rs.

use serde::Deserialize;

type P = [f64; 2];

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Knife {
    /// Abstand Klingenspitze – Drehachse in mm
    pub off: f64,
    /// so tief bleibt die Spitze beim Drehen an einer Ecke im Material (mm)
    pub lift: f64,
}

/// Ecken bis hierhin fährt das Messer ohne Anheben (Grad)
const SWIVEL_DEG: f64 = 20.0;
const ARC_STEP_DEG: f64 = 5.0;
/// geschlossene Linien: so weit über den Anfang hinaus, damit der Schnitt sicher zu ist (mm)
const OVERCUT: f64 = 1.0;
const SAME: f64 = 0.005;
/// Schneide nach rechts (X+): so dreht man das Messer vor dem Start
pub const START: P = [1.0, 0.0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    /// Messer oben: im Eilgang hierhin, dann auf Dreh-Tiefe
    Start(P),
    /// im Material fahren
    To(P),
    /// hoch auf Dreh-Tiefe
    Up,
    /// hinunter auf Schnitt-Tiefe
    Down,
}

fn dir(a: P, b: P) -> P {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
}
fn turn(a: P, b: P) -> f64 {
    (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1])
}

/// Weg der Achse für eine Linie der Klingenspitze, einmal herum. `blade` = wohin die Schneide zeigt (bleibt beim
/// Anheben so stehen); danach die neue Richtung. Leer = Linie zu kurz
pub fn path(line: &[P], closed: bool, off: f64, blade: &mut P) -> Vec<Move> {
    let mut t: Vec<P> = Vec::with_capacity(line.len() + 8);
    for p in line.iter().chain(line.first().filter(|_| closed)) {
        if p.iter().all(|v| v.is_finite()) && t.last().is_none_or(|q| (p[0] - q[0]).hypot(p[1] - q[1]) > SAME) {
            t.push(*p);
        }
    }
    if t.len() < 2 {
        return vec![];
    }
    if closed {
        // ein Stück weiter als einmal herum
        let (n, mut left) = (t.len(), OVERCUT);
        for k in 1..n {
            let (a, b) = (t[k - 1], t[k]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            if l >= left {
                t.push([a[0] + (b[0] - a[0]) * left / l, a[1] + (b[1] - a[1]) * left / l]);
                break;
            }
            t.push(b);
            left -= l;
        }
    }
    let off = if off.is_finite() { off.max(0.0) } else { 0.0 };
    let at = |q: P, d: P| [q[0] + off * d[0], q[1] + off * d[1]];
    let mut out = vec![Move::Start(at(t[0], *blade))];
    let swing = |out: &mut Vec<Move>, c: P, from: P, to: P| {
        let a = turn(from, to);
        let n = (a.abs().to_degrees() / ARC_STEP_DEG).ceil().max(1.0) as usize;
        for k in 1..n {
            let (s, co) = (a * k as f64 / n as f64).sin_cos();
            out.push(Move::To(at(c, [from[0] * co - from[1] * s, from[0] * s + from[1] * co])));
        }
        out.push(Move::To(at(c, to)));
    };
    let mut d = dir(t[0], t[1]);
    swing(&mut out, t[0], *blade, d);
    out.push(Move::Down);
    for k in 1..t.len() {
        out.push(Move::To(at(t[k], d)));
        if k + 1 < t.len() {
            let nd = dir(t[k], t[k + 1]);
            if turn(d, nd).abs().to_degrees() > SWIVEL_DEG {
                out.push(Move::Up);
                swing(&mut out, t[k], d, nd);
                out.push(Move::Down);
            } else {
                out.push(Move::To(at(t[k], nd)));
            }
            d = nd;
        }
    }
    *blade = d;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Das Messer nachspielen: die Spitze wird im Abstand `off` hinter der Achse hergezogen (feine Schritte)
    fn drag(moves: &[Move], off: f64, blade: P) -> Vec<(bool, P)> {
        let (mut axis, mut tip, mut deep, mut out) = ([0.0; 2], [0.0; 2], false, vec![]);
        for m in moves {
            match *m {
                Move::Start(p) => {
                    axis = p;
                    tip = [p[0] - off * blade[0], p[1] - off * blade[1]];
                }
                Move::Up => deep = false,
                Move::Down => deep = true,
                Move::To(p) => {
                    let n = (((p[0] - axis[0]).hypot(p[1] - axis[1]) / 0.002).ceil() as usize).max(1);
                    let from = axis;
                    for k in 1..=n {
                        let f = k as f64 / n as f64;
                        axis = [from[0] + (p[0] - from[0]) * f, from[1] + (p[1] - from[1]) * f];
                        let (dx, dy) = (axis[0] - tip[0], axis[1] - tip[1]);
                        let l = dx.hypot(dy);
                        tip = [axis[0] - dx / l * off, axis[1] - dy / l * off];
                        out.push((deep, tip));
                    }
                }
            }
        }
        out
    }
    fn far(p: P, line: &[P]) -> f64 {
        line.windows(2)
            .map(|w| {
                let (v, u) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
                let f = ((v[0] * u[0] + v[1] * u[1]) / (v[0] * v[0] + v[1] * v[1])).clamp(0.0, 1.0);
                (u[0] - v[0] * f).hypot(u[1] - v[1] * f)
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn the_tip_follows_the_line() {
        let sq: Vec<P> = vec![[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]];
        let mut ring = sq.clone();
        ring.push(sq[0]);
        let mut blade = START;
        let m = path(&sq, true, 1.5, &mut blade);
        let tip = drag(&m, 1.5, START);
        assert!(tip.iter().all(|(_, p)| far(*p, &ring) < 0.02), "{}", tip.iter().map(|t| far(t.1, &ring)).fold(0.0, f64::max));
        // all four corners are turned with the blade raised, also the first one when it comes round
        assert_eq!(m.iter().filter(|x| **x == Move::Up).count(), 4);
        assert!((blade[0] - 1.0).abs() < 1e-9);
        // cut past the start: closed for sure
        assert!((tip.last().unwrap().1[0] - 1.0).abs() < 0.02 && tip.last().unwrap().1[1].abs() < 0.02);
        // next line the other way: the blade first turns on the spot, still raised
        let back = path(&[[10.0, 0.0], [0.0, 0.0]], false, 1.5, &mut blade);
        assert_eq!(back[0], Move::Start([11.5, 0.0]));
        assert!(drag(&back, 1.5, START).iter().filter(|t| t.0).all(|t| t.1[1].abs() < 0.02));
        assert!((blade[0] + 1.0).abs() < 1e-9);
    }

    #[test]
    fn round_shapes_without_lifting() {
        let c: Vec<P> = (0..120).map(|k| (k as f64 * 3.0).to_radians().sin_cos()).map(|(s, c)| [20.0 * c, 20.0 * s]).collect();
        let mut blade = START;
        let m = path(&c, true, 1.0, &mut blade);
        assert!(!m.contains(&Move::Up));
        assert!(drag(&m, 1.0, START).iter().filter(|t| t.0).all(|(_, p)| (p[0].hypot(p[1]) - 20.0).abs() < 0.08));
    }

    #[test]
    fn nothing_for_points_and_nonsense() {
        let mut blade = START;
        assert!(path(&[[1.0, 1.0], [1.0, 1.001]], false, 1.0, &mut blade).is_empty());
        assert!(path(&[], true, 1.0, &mut blade).is_empty());
        let m = path(&[[0.0, 0.0], [f64::NAN, 1.0], [5.0, 0.0]], false, f64::NAN, &mut blade);
        assert_eq!(m, [Move::Start([0.0, 0.0]), Move::To([0.0, 0.0]), Move::Down, Move::To([5.0, 0.0])]);
    }
}
