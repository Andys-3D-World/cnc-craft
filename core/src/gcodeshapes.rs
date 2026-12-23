//! G-CODE ZURÜCK IN FORMEN: aus den Bewegungen (gcodesim.rs) werden Formen zum Weiterarbeiten.
//!
//! - Dieselbe Bahn in mehreren Tiefen wird eine Form mit der größten Tiefe. Stücke, die ganz auf einer längeren Bahn liegen
//!   (letzter Gang mit Haltestegen, Rampen), gehören zu ihr.
//! - Bögen zum An- und Wegfahren fallen weg, wenn der Rest eine geschlossene Bahn ist.
//! - Senkrecht hinein und wieder hinaus ist eine Bohrung, auch in mehreren Stufen.
//! - Runde Bahnen werden Kreise.
//!
//! Es bleibt die Bahn der Fräser-Mitte: wie dick der Fräser war und auf welcher Seite er lief, steht nicht im Programm.
use crate::arcfit::fit_circle;
use crate::gcodesim::{parse, Options, MOVE_CUT};

type XY = [f64; 2];
/// so weit darf ein Punkt neben der Bahn liegen, um noch dazuzugehören (mm)
const NEAR: f64 = 0.03;
/// darüber werden Bahnen nicht mehr verglichen (gefüllte Laser-Flächen, 3D-Reliefs)
const MAX_RUNS: usize = 20_000;

#[derive(Clone, Debug)]
pub struct Path {
    pub pts: Vec<XY>,
    pub closed: bool,
    /// tiefster Punkt (mm, negativ = im Material); 0 beim Laser
    pub z: f64,
}
#[derive(Default, Debug)]
pub struct Found {
    pub paths: Vec<Path>,
    /// Mitte, Radius, Tiefe
    pub circles: Vec<(XY, f64, f64)>,
    pub holes: Vec<(XY, f64)>,
    /// Bahnen im Programm vor dem Zusammenlegen
    pub runs: usize,
    /// so viele Bahnen ändern unterwegs die Tiefe (3D, V-Gravur): Ihre Formen haben nur eine
    pub sloped: usize,
    pub too_many: bool,
}

fn dist(a: XY, b: XY) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn length(p: &[XY]) -> f64 {
    p.windows(2).map(|w| dist(w[0], w[1])).sum()
}
fn bounds(p: &[XY]) -> [f64; 4] {
    p.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}
fn near(q: XY, path: &[XY]) -> bool {
    path.windows(2).any(|w| {
        if q[0] < w[0][0].min(w[1][0]) - NEAR || q[0] > w[0][0].max(w[1][0]) + NEAR || q[1] < w[0][1].min(w[1][1]) - NEAR || q[1] > w[0][1].max(w[1][1]) + NEAR {
            return false;
        }
        let (d, e) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [q[0] - w[0][0], q[1] - w[0][1]]);
        let l = d[0] * d[0] + d[1] * d[1];
        let t = if l > 0.0 { ((e[0] * d[0] + e[1] * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
        (e[0] - t * d[0]).hypot(e[1] - t * d[1]) <= NEAR
    })
}

/// offene Bahn, die nach einem kurzen Anfahren einmal ganz herum läuft: nur die Runde
fn loop_of(p: &[XY]) -> Option<Vec<XY>> {
    let n = p.len();
    let all = length(p);
    let reach = (n / 4).clamp(1, 200);
    let mut best: Option<(f64, usize, usize)> = None;
    for i in 0..reach.min(n) {
        for j in (n.saturating_sub(reach + 1)..n).rev() {
            if j < i + 3 || dist(p[i], p[j]) > 0.01 {
                continue;
            }
            let l = length(&p[i..=j]);
            if l > 0.6 * all && best.is_none_or(|b| l > b.0) {
                best = Some((l, i, j));
            }
        }
    }
    best.map(|(_, i, j)| p[i..=j].to_vec())
}

pub fn read(text: &str) -> Found {
    let p = parse(text, &Options { arc_tol: Some(0.005), ..Default::default() });
    let mut out = Found::default();
    let mut runs: Vec<Path> = vec![];
    let mut holes: Vec<(XY, f64)> = vec![];
    // gerade offene Bahn und ob sie die Tiefe wechselt
    let mut cur: Option<(Path, bool)> = None;
    let mut done = |c: &mut Option<(Path, bool)>, out: &mut Found| {
        if let Some((p, slope)) = c.take() {
            if p.pts.len() > 1 && length(&p.pts) > 1e-3 {
                out.runs += 1;
                out.sloped += slope as usize;
                runs.push(p);
            }
        }
    };
    let n = p.x0.len();
    // fräst das Programm unter 0, sind Vorschub-Fahrten darüber in der Luft (Nullpunkt auf dem Bett: alles liegt über 0)
    let below = (0..n).any(|i| p.kind[i] == MOVE_CUT && p.z1[i] < -1e-4);
    let air = |i: usize| below && p.z0[i] > 1e-4 && p.z1[i] > 1e-4;
    for i in 0..n {
        let (a, b) = ([p.x0[i] as f64, p.y0[i] as f64], [p.x1[i] as f64, p.y1[i] as f64]);
        let (z0, z1) = (p.z0[i] as f64, p.z1[i] as f64);
        let (go, flat) = (dist(a, b) > 1e-4, (z1 - z0).abs() < 1e-4);
        if p.kind[i] != MOVE_CUT || air(i) {
            done(&mut cur, &mut out);
            continue;
        }
        if !go {
            done(&mut cur, &mut out);
            // hinein: nur eine Bohrung, wenn es danach nicht im Material weitergeht
            let next = (i + 1..n).find(|&k| dist([p.x0[k] as f64, p.y0[k] as f64], [p.x1[k] as f64, p.y1[k] as f64]) > 1e-4);
            let up = (i + 1..next.unwrap_or(n)).any(|k| p.z1[k] > p.z0[k] + 1e-4);
            if z1 < z0 - 1e-4 && (up || next.is_none_or(|k| p.kind[k] != MOVE_CUT)) {
                match holes.iter_mut().rev().take(400).find(|h| dist(h.0, b) < 0.005) {
                    Some(h) => h.1 = h.1.min(z1),
                    None => holes.push((b, z1)),
                }
            }
            continue;
        }
        // flache und schräge Stücke getrennt, damit eine Rampe nicht die Runde verbiegt
        let fits = cur.as_ref().is_some_and(|(c, slope)| *slope != flat && dist(*c.pts.last().unwrap_or(&[f64::MAX; 2]), a) < 1e-3 && (!flat || (c.z - z1).abs() < 1e-3));
        if !fits {
            done(&mut cur, &mut out);
            cur = Some((Path { pts: vec![a], closed: false, z: z0.min(z1) }, !flat));
        }
        if let Some((c, _)) = &mut cur {
            c.pts.push(b);
            c.z = c.z.min(z1);
        }
    }
    done(&mut cur, &mut out);
    for r in &mut runs {
        r.closed = r.pts.len() > 3 && dist(r.pts[0], r.pts[r.pts.len() - 1]) < 0.01;
        if !r.closed {
            if let Some(l) = loop_of(&r.pts) {
                (r.pts, r.closed) = (l, true);
            }
        }
    }
    // lange zuerst: kürzere, die ganz darauf liegen, machen sie nur tiefer
    out.too_many = runs.len() > MAX_RUNS;
    let mut keep: Vec<(Path, [f64; 4])> = vec![];
    if out.too_many {
        keep = runs.into_iter().map(|r| (r, [0.0; 4])).collect();
    } else {
        let mut order: Vec<(usize, f64)> = runs.iter().enumerate().map(|(i, r)| (i, length(&r.pts) + if r.closed { 0.02 } else { 0.0 })).collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut slots: Vec<usize> = vec![];
        for (i, _) in order {
            let r = &runs[i];
            let b = bounds(&r.pts);
            let home = keep.iter_mut().find(|(k, kb)| {
                kb[0] <= b[0] + NEAR && kb[1] <= b[1] + NEAR && kb[2] >= b[2] - NEAR && kb[3] >= b[3] - NEAR && r.pts.iter().all(|q| near(*q, &k.pts)) && r.pts.windows(2).all(|w| near([(w[0][0] + w[1][0]) / 2.0, (w[0][1] + w[1][1]) / 2.0], &k.pts))
            });
            match home {
                Some((k, _)) => k.z = k.z.min(r.z),
                None => {
                    keep.push((r.clone(), b));
                    slots.push(i);
                }
            }
        }
        // zurück in die Reihenfolge des Programms
        let mut back: Vec<(usize, (Path, [f64; 4]))> = slots.into_iter().zip(keep).collect();
        back.sort_by_key(|b| b.0);
        keep = back.into_iter().map(|b| b.1).collect();
    }
    for (mut r, _) in keep {
        if r.closed {
            r.pts.pop();
            if let Some([x, y, rad]) = fit_circle(&r.pts, 0.02) {
                out.circles.push(([x, y], rad, r.z));
                continue;
            }
        }
        out.paths.push(r);
    }
    out.holes = holes;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_tabs_and_ramps_become_one_shape() {
        // Rechteck 40 × 20 in zwei Gängen, der zweite mit einem Haltesteg (Z −1) auf der unteren Seite und einer Rampe
        let g = "G21 G90\nM3 S10000\nG0 Z5\nG0 X10 Y10\nG1 Z-1 F100\nG1 X50\nG1 Y30\nG1 X10\nG1 Y10\nG1 X20 Z-3\nG1 X25\nG1 Z-1\nG1 X30\nG1 Z-3\nG1 X50\nG1 Y30\nG1 X10\nG1 Y10\nG1 X20\nG0 Z5\nM5";
        let f = read(g);
        assert_eq!((f.paths.len(), f.circles.len(), f.holes.len()), (1, 0, 0), "{f:?}");
        let p = &f.paths[0];
        assert!(p.closed && p.pts.len() == 4 && (p.z + 3.0).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn leads_go_circles_stay_and_holes_are_drilled() {
        // Kreis r 10 um (50, 50) mit Bogen hinein und hinaus, dann eine Bohrung in zwei Stufen und eine mit G81
        let g = "G21 G90 G17\nM3 S1\nG0 Z5\nG0 X65 Y55\nG1 Z-2 F100\nG3 X60 Y50 I0 J-5\nG3 X60 Y50 I-10 J0\nG3 X65 Y45 I5 J0\nG0 Z5\nG0 X20 Y20\nG1 Z-1\nG0 Z1\nG1 Z-4\nG0 Z5\nG81 X30 Y20 Z-6 R1 F100\nG80\nM5";
        let f = read(g);
        assert_eq!((f.paths.len(), f.circles.len(), f.holes.len()), (0, 1, 2), "{f:?}");
        let (c, r, z) = f.circles[0];
        assert!((c[0] - 50.0).abs() < 0.01 && (c[1] - 50.0).abs() < 0.01 && (r - 10.0).abs() < 0.01 && (z + 2.0).abs() < 1e-6);
        assert!((f.holes[0].1 + 4.0).abs() < 1e-6 && (f.holes[1].1 + 6.0).abs() < 1e-6);
    }

    #[test]
    fn feed_moves_in_the_air_are_left_out_and_no_spindle_word_is_needed() {
        let f = read("G21\nG90\nG0 Z5\nG1 X20 Y0 F2000\nG1 Z-1 F100\nG1 X40\nG1 Z5\nG1 X0");
        assert_eq!(f.paths.len(), 1, "{f:?}");
        assert_eq!(f.paths[0].pts, vec![[20.0, 0.0], [40.0, 0.0]]);
        // Nullpunkt auf dem Bett: alles über 0, nichts fällt weg
        assert_eq!(read("G21\nG90\nG0 X0 Y0 Z20\nG1 Z4 F100\nG1 X40").paths.len(), 1);
    }

    #[test]
    fn laser_lines_and_reliefs_stay_lines() {
        // Laser: zweimal dieselbe Linie, dazwischen mit S0 zurück
        let f = read("G21 G90\nM4 S0\nG0 X0 Y0\nG1 X30 S500 F1000\nG1 X0 S0\nG1 X30 S500\nM5");
        assert_eq!((f.paths.len(), f.runs, f.sloped), (1, 2, 0), "{f:?}");
        assert!(!f.paths[0].closed && f.paths[0].z == 0.0);
        // 3D: die Tiefe ändert sich unterwegs, die tiefste Stelle zählt
        let f = read("G21 G90\nM3 S1\nG0 Z5\nG0 X0 Y0\nG1 Z0 F100\nG1 X10 Z-1\nG1 X20 Z-3\nG1 X30 Z0\nG0 Z5\nM5");
        assert_eq!((f.paths.len(), f.sloped, f.holes.len()), (1, 1, 0), "{f:?}");
        assert!((f.paths[0].z + 3.0).abs() < 1e-6 && f.paths[0].pts.len() == 4);
    }
}
