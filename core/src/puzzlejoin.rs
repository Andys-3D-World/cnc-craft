//! PUZZLE IN EINER FORM: Wo der Umriss ein Feld nur streift, bliebe ein Splitter übrig, der verloren geht. Solche Reste hängen hier am
//! Nachbarteil: Die Trennlinie dazwischen fällt weg, alle anderen Linien bleiben, wie sie sind.
use crate::flatkit::area_of;
use crate::motifs::gap;
use crate::nameconnect::{clip_lines, grow, ScoreLine, XY};
use crate::polyclip::{run, Multi, Op};

/// Raster: `p[i][j]` = Ecken, `across[j][i]` = Kante von p[i][j] nach p[i + 1][j] (j = 1 …), `up[i][j]` = Kante nach p[i][j + 1]
/// (i = 1 …), jeweils mit beiden Enden. Die äußeren Kanten bleiben leer
pub struct Grid {
    pub w: f64,
    pub h: f64,
    pub p: Vec<Vec<XY>>,
    pub across: Vec<Vec<Vec<XY>>>,
    pub up: Vec<Vec<Vec<XY>>>,
}

/// ein Feld als Ring; am Rand reicht es über das Blatt hinaus
fn cell(g: &Grid, i: usize, j: usize) -> Vec<XY> {
    let (nc, nr) = (g.p.len() - 1, g.p[0].len() - 1);
    const OUT: f64 = 5.0;
    let x = |i: usize, j: usize| if i == 0 { -OUT } else if i == nc { g.w + OUT } else { g.p[i][j][0] };
    let y = |i: usize, j: usize| if j == 0 { -OUT } else if j == nr { g.h + OUT } else { g.p[i][j][1] };
    let mut r: Vec<XY> = vec![];
    let corner = |r: &mut Vec<XY>, i: usize, j: usize| r.push([x(i, j), y(i, j)]);
    corner(&mut r, i, j);
    if j > 0 { r.extend(&g.across[j][i]) }
    corner(&mut r, i + 1, j);
    if i + 1 < nc { r.extend(&g.up[i + 1][j]) }
    corner(&mut r, i + 1, j + 1);
    if j + 1 < nr { r.extend(g.across[j + 1][i].iter().rev()) }
    corner(&mut r, i, j + 1);
    if i > 0 { r.extend(g.up[i][j].iter().rev()) }
    r.dedup();
    r
}
fn size(p: &[Vec<XY>]) -> f64 {
    p.iter().enumerate().map(|(k, r)| r.windows(2).map(|e| e[0][0] * e[1][1] - e[1][0] * e[0][1]).sum::<f64>().abs() / 2.0 * if k == 0 { 1.0 } else { -1.0 }).sum()
}
fn long(l: &[XY]) -> f64 {
    l.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

/// Schnittmenge von Feld und Umriss. Liegen Punkte genau aufeinander, klappt das manchmal nicht: dann ein Haar daneben noch einmal
fn meet(cell: &[XY], shape: &Multi) -> Multi {
    let whole = size(&area_of(cell.to_vec())[0]);
    for k in 0..6 {
        let d = [0.0, 0.0011, -0.0017, 0.0029, -0.0037, 0.0053][k];
        let c = area_of(cell.iter().map(|q| [q[0] + d, q[1] - 0.6 * d]).collect());
        let (Ok(m), Ok(rest)) = (run(Op::Intersection, &[c.clone(), shape.clone()]), run(Op::Difference, &[c, shape.clone()])) else { continue };
        // Teil im Umriss und Teil daneben ergeben zusammen das ganze Feld
        let sum: f64 = m.iter().chain(&rest).map(|p| size(p)).sum();
        if (sum - whole).abs() < 0.01 * whole {
            return m;
        }
    }
    vec![]
}

/// Trennlinien im Umriss und wie viele Teile es werden. Kleiner als `share` eines Feldes bleibt kein Teil
/// allein. `None`: Die Felder decken den Umriss nicht ganz ab, dann lieber die Linien, wie sie waren
pub fn join(g: &Grid, outline: &[XY], share: f64) -> Option<(Vec<ScoreLine>, usize)> {
    let shape = area_of(outline.to_vec());
    // ein Stück über den Umriss hinaus, damit die Teile sicher auseinandergehen
    let wide = grow(&shape, 0.4, false);
    let (nc, nr) = (g.p.len() - 1, g.p[0].len() - 1);
    let mut faces: Vec<(Vec<Vec<XY>>, f64)> = vec![];
    let mut of: Vec<Vec<Vec<usize>>> = vec![vec![vec![]; nr]; nc];
    for i in 0..nc {
        for j in 0..nr {
            let m = meet(&cell(g, i, j), &shape);
            for p in m {
                let a = size(&p);
                if a > 0.01 {
                    of[i][j].push(faces.len());
                    faces.push((p, a));
                }
            }
        }
    }
    let (all, whole) = (faces.iter().map(|f| f.1).sum::<f64>(), size(&shape[0]));
    if (all - whole).abs() > 0.004 * whole {
        return None;
    }
    // jedes Linienstück zwischen seinen beiden Teilen
    struct Bit { pts: Vec<XY>, len: f64, ab: Option<(usize, usize)>, row: usize }
    let near = |q: XY, list: &[usize]| -> Option<usize> {
        list.iter().map(|k| (*k, gap(&faces[*k].0[0], q).abs())).filter(|v| v.1 < 0.5).min_by(|a, b| a.1.total_cmp(&b.1)).map(|v| v.0)
    };
    let mut bits: Vec<Bit> = vec![];
    let mut add = |pts: &[XY], a: &[usize], b: &[usize], row: usize| {
        for l in clip_lines(&[ScoreLine { pts: pts.to_vec(), closed: false }], &wide, 0.0) {
            // Mitte des Stücks auf halber Länge
            let (all, mut s) = (long(&l.pts), 0.0);
            let mut mid = l.pts[0];
            for w in l.pts.windows(2) {
                let d = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
                if s + d >= all / 2.0 && d > 0.0 {
                    let t = (all / 2.0 - s) / d;
                    mid = [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
                    break;
                }
                s += d;
            }
            bits.push(Bit { len: all, ab: near(mid, a).zip(near(mid, b)), pts: l.pts, row });
        }
    };
    for j in 1..nr {
        for i in 0..nc {
            add(&g.across[j][i], &of[i][j - 1], &of[i][j], j);
        }
    }
    for i in 1..nc {
        for j in 0..nr {
            add(&g.up[i][j], &of[i - 1][j], &of[i][j], nr + i);
        }
    }
    // Reste an den Nachbarn mit der längsten gemeinsamen Linie hängen, die kleinsten zuerst
    let mut group: Vec<usize> = (0..faces.len()).collect();
    let mut area: Vec<f64> = faces.iter().map(|f| f.1).collect();
    let small = share * g.w * g.h / (nc * nr) as f64;
    let mut stuck = vec![false; faces.len()];
    while let Some(k) = (0..faces.len()).filter(|k| group[*k] == *k && !stuck[*k] && area[*k] < small).min_by(|a, b| area[*a].total_cmp(&area[*b])) {
        let mut shared = vec![0.0; faces.len()];
        for b in &bits {
            if let Some((x, y)) = b.ab.map(|(x, y)| (group[x], group[y])) {
                if x == k && y != k { shared[y] += b.len }
                if y == k && x != k { shared[x] += b.len }
            }
        }
        match (0..faces.len()).filter(|n| shared[*n] > 0.0).max_by(|a, b| shared[*a].total_cmp(&shared[*b])) {
            Some(n) => {
                group.iter_mut().filter(|v| **v == k).for_each(|v| *v = n);
                area[n] += area[k];
            }
            None => stuck[k] = true,
        }
    }
    let mut out: Vec<(usize, Vec<XY>)> = vec![];
    for b in bits {
        if !b.ab.is_some_and(|(x, y)| group[x] != group[y]) {
            continue;
        }
        // geht das vorige Stück hier weiter, wird es eine Linie
        match out.last_mut() {
            Some((row, l)) if *row == b.row && (l[l.len() - 1][0] - b.pts[0][0]).hypot(l[l.len() - 1][1] - b.pts[0][1]) < 1e-6 => l.extend_from_slice(&b.pts[1..]),
            _ => out.push((b.row, b.pts)),
        }
    }
    let n = (0..faces.len()).filter(|k| group[*k] == *k).count();
    Some((out.into_iter().map(|(_, pts)| ScoreLine { pts, closed: false }).collect(), n))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// straight cuts on a 100 × 100 sheet, 4 × 4 cells
    fn grid() -> Grid {
        let p: Vec<Vec<XY>> = (0..=4).map(|i| (0..=4).map(|j| [25.0 * i as f64, 25.0 * j as f64]).collect()).collect();
        let across = (0..=4).map(|j| (0..4).map(|i| vec![p[i][j], p[i + 1][j]]).collect()).collect();
        let up = (0..=4).map(|i| (0..4).map(|j| vec![p[i][j], p[i][j + 1]]).collect()).collect();
        Grid { w: 100.0, h: 100.0, p, across, up }
    }
    #[test]
    fn a_full_sheet_keeps_every_line() {
        let (l, n) = join(&grid(), &[[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]], 0.3).unwrap();
        assert_eq!((l.len(), n), (6, 16));
        assert!(l.iter().all(|l| (long(&l.pts) - 100.0).abs() < 1e-6), "{:?}", l.iter().map(|l| long(&l.pts)).collect::<Vec<_>>());
    }
    /// a strip that reaches 3 mm into the second row: these four bits belong to the pieces below
    #[test]
    fn slivers_join_their_neighbour() {
        let strip = [[0.0, 0.0], [100.0, 0.0], [100.0, 28.0], [0.0, 28.0]];
        let (l, n) = join(&grid(), &strip, 0.3).unwrap();
        assert_eq!(n, 4);
        // only the three upright cuts are left
        assert_eq!(l.len(), 3);
        assert!(l.iter().all(|l| l.pts.iter().all(|q| (q[0] / 25.0).fract().abs() < 1e-9)));
        // without the rule there are eight pieces
        assert_eq!(join(&grid(), &strip, 0.0).unwrap().1, 8);
    }
    #[test]
    fn no_piece_is_tiny_in_any_shape() {
        for id in crate::puzzle::MORE.into_iter().chain(["heart"]) {
            let r = crate::contours::sized(id, 100.0, 100.0).unwrap();
            let g = grid();
            let (l, n) = join(&g, &r, 0.35).unwrap();
            // cut the shape along the lines and measure what falls out
            let cuts: Vec<Multi> = l.iter().map(|l| {
                let mut m: Vec<Multi> = vec![];
                for w in l.pts.windows(2) {
                    let (d, k) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]));
                    let o = [-d[1] / k * 0.01, d[0] / k * 0.01];
                    m.push(area_of(vec![[w[0][0] - o[0], w[0][1] - o[1]], [w[1][0] - o[0], w[1][1] - o[1]], [w[1][0] + o[0], w[1][1] + o[1]], [w[0][0] + o[0], w[0][1] + o[1]]]));
                }
                run(Op::Union, &m).unwrap()
            }).collect();
            let mut all = vec![area_of(r)];
            all.extend(cuts);
            let left = run(Op::Difference, &all).unwrap();
            let sizes: Vec<f64> = left.iter().map(|p| size(p)).collect();
            assert_eq!(left.len(), n, "{id} {sizes:?}");
            assert!(sizes.iter().all(|a| *a > 0.3 * 625.0), "{id} {sizes:?}");
        }
    }
}
