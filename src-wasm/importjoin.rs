//! IMPORT: OFFENE LINIEN ZU KONTUREN VERBINDEN – wie joinPaths in src/importers/common.ts bisher, Schritt für Schritt
//! (tests/importJoinRust.test.ts vergleicht mit der TypeScript-Fassung). Doppelte Punkte fallen weg, offene Linien,
//! deren Enden sich treffen, werden geschlossen, dann werden Linien Ende an Ende aneinandergehängt (erst hinten, dann
//! vorne), so lange etwas in der Nähe liegt. Ein Raster über die Endpunkte hält es auch bei tausenden Linien schnell.
//! Die Reihenfolge, in der Kandidaten geprüft werden, ist dieselbe wie im Fenster (Zellen −1…1, je Zelle in der
//! Reihenfolge des Eintragens) – bei gleichem Abstand gewinnt wie dort der zuletzt geprüfte.

use crate::gcodesim::hypot2;
use std::collections::HashMap;

pub type P = [f64; 2];

/// Herkunft in der Datei (DXF-Handle bzw. SVG-id, Ebene)
#[derive(Clone, Default)]
pub struct Origin {
    pub keys: Option<Vec<String>>,
    pub layer: Option<String>,
}

pub struct ImpPath {
    pub pts: Vec<P>,
    pub closed: bool,
    pub origin: Origin,
}

fn dist(a: P, b: P) -> f64 {
    hypot2(a[0] - b[0], a[1] - b[1])
}

fn dedupe(pts: &[P], eps: f64) -> Vec<P> {
    let mut out: Vec<P> = vec![];
    for &p in pts {
        if !p[0].is_finite() || !p[1].is_finite() {
            continue;
        }
        if out.last().is_none_or(|&l| dist(l, p) > eps) {
            out.push(p);
        }
    }
    out
}

/// Herkunft einer verbundenen Kontur: alle Kennungen (sortiert wie in JavaScript, nach UTF-16); Ebene nur, wenn alle
/// Stücke auf derselben liegen
fn origin_of(parts: &[&Origin]) -> Origin {
    let mut keys: Vec<String> = vec![];
    for p in parts {
        for k in p.keys.iter().flatten() {
            if !keys.contains(k) {
                keys.push(k.clone());
            }
        }
    }
    keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let layer = parts
        .first()
        .and_then(|p| p.layer.clone())
        .filter(|l| !l.is_empty() && parts.iter().all(|p| p.layer.as_ref() == Some(l)));
    Origin {
        keys: (!keys.is_empty()).then_some(keys),
        layer,
    }
}

/// Zellen-Schlüssel wie `${Math.floor(x / cell)},${…}` (−0 und 0 sind dieselbe Zelle)
fn cell_key(x: f64, y: f64) -> (u64, u64) {
    ((x + 0.0).to_bits(), (y + 0.0).to_bits())
}

pub fn join(paths: &[ImpPath], tol: f64) -> Vec<ImpPath> {
    let mut done: Vec<ImpPath> = vec![];
    let mut open: Vec<Vec<P>> = vec![];
    let mut from: Vec<&Origin> = vec![];
    for p in paths {
        let mut pts = dedupe(&p.pts, tol * 0.01);
        if pts.len() < 2 {
            continue;
        }
        if p.closed {
            done.push(ImpPath {
                pts,
                closed: true,
                origin: origin_of(&[&p.origin]),
            });
            continue;
        }
        // offene Linie, deren Enden sich treffen → geschlossen
        if pts.len() > 2 && dist(pts[0], pts[pts.len() - 1]) <= tol {
            pts.pop();
            done.push(ImpPath {
                pts,
                closed: true,
                origin: origin_of(&[&p.origin]),
            });
            continue;
        }
        open.push(pts);
        from.push(&p.origin);
    }

    let cell = (tol * 4.0).max(1e-6);
    let fl = |v: f64| (v / cell).floor();
    // je Zelle die Linien in der Reihenfolge des Eintragens (wie ein Set in JavaScript)
    let mut index: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    let ends = |o: &Vec<P>| [o[0], o[o.len() - 1]];
    for (i, o) in open.iter().enumerate() {
        for p in ends(o) {
            let set = index.entry(cell_key(fl(p[0]), fl(p[1]))).or_default();
            if !set.contains(&i) {
                set.push(i);
            }
        }
    }
    let del = |index: &mut HashMap<(u64, u64), Vec<usize>>, o: &Vec<P>, i: usize| {
        for p in ends(o) {
            if let Some(set) = index.get_mut(&cell_key(fl(p[0]), fl(p[1]))) {
                set.retain(|&j| j != i);
            }
        }
    };
    let mut alive = vec![true; open.len()];
    let find_near = |index: &HashMap<(u64, u64), Vec<usize>>, alive: &[bool], open: &[Vec<P>], p: P| -> Option<(usize, bool)> {
        let (cx, cy) = (fl(p[0]), fl(p[1]));
        let mut best = None;
        let mut best_d = tol;
        for dx in [-1.0, 0.0, 1.0] {
            for dy in [-1.0, 0.0, 1.0] {
                let Some(set) = index.get(&cell_key(cx + dx, cy + dy)) else {
                    continue;
                };
                for &j in set {
                    if !alive[j] {
                        continue;
                    }
                    let (a, b) = (open[j][0], open[j][open[j].len() - 1]);
                    let (da, db) = (dist(p, a), dist(p, b));
                    if da <= best_d {
                        best_d = da;
                        best = Some((j, true));
                    }
                    if db <= best_d {
                        best_d = db;
                        best = Some((j, false));
                    }
                }
            }
        }
        best
    };

    for i in 0..open.len() {
        if !alive[i] {
            continue;
        }
        let mut chain = open[i].clone();
        let mut parts = vec![from[i]];
        del(&mut index, &open[i], i);
        alive[i] = false;
        loop {
            // am Ende anhängen
            if let Some((j, at_start)) = find_near(&index, &alive, &open, chain[chain.len() - 1]) {
                del(&mut index, &open[j], j);
                alive[j] = false;
                parts.push(from[j]);
                let seg: Vec<P> = if at_start {
                    open[j].clone()
                } else {
                    open[j].iter().rev().copied().collect()
                };
                chain.extend_from_slice(&seg[1..]);
                continue;
            }
            // vorne anhängen
            if let Some((j, at_start)) = find_near(&index, &alive, &open, chain[0]) {
                del(&mut index, &open[j], j);
                alive[j] = false;
                parts.push(from[j]);
                let seg: Vec<P> = if at_start {
                    open[j].iter().rev().copied().collect()
                } else {
                    open[j].clone()
                };
                let mut c = seg[..seg.len() - 1].to_vec();
                c.extend_from_slice(&chain);
                chain = c;
                continue;
            }
            break;
        }
        let closed = chain.len() > 2 && dist(chain[0], chain[chain.len() - 1]) <= tol;
        if closed {
            chain.pop();
        }
        done.push(ImpPath {
            pts: chain,
            closed,
            origin: origin_of(&parts),
        });
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(pts: &[P], key: &str, layer: &str) -> ImpPath {
        ImpPath {
            pts: pts.to_vec(),
            closed: false,
            origin: Origin {
                keys: Some(vec![key.into()]),
                layer: Some(layer.into()),
            },
        }
    }

    #[test]
    fn four_lines_become_one_closed_square() {
        let p = vec![
            line(&[[0.0, 0.0], [10.0, 0.0]], "b", "L"),
            line(&[[10.0, 10.0], [0.0, 10.0]], "a", "L"),
            line(&[[10.0, 0.005], [10.0, 10.0]], "d", "L"),
            line(&[[0.0, 10.0], [0.0, 0.0]], "c", "L"),
        ];
        let r = join(&p, 0.01);
        assert_eq!(r.len(), 1);
        assert!(r[0].closed);
        assert_eq!(r[0].pts.len(), 4);
        assert_eq!(r[0].origin.keys.as_ref().unwrap(), &["a", "b", "c", "d"]);
        assert_eq!(r[0].origin.layer.as_deref(), Some("L"));
    }

    #[test]
    fn far_lines_stay_open_and_mixed_layers_drop_the_layer() {
        let p = vec![
            line(&[[0.0, 0.0], [10.0, 0.0]], "a", "L1"),
            line(&[[10.0, 0.0], [20.0, 5.0]], "b", "L2"),
            line(&[[50.0, 50.0], [60.0, 50.0]], "c", "L1"),
        ];
        let r = join(&p, 0.01);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].pts, vec![[0.0, 0.0], [10.0, 0.0], [20.0, 5.0]]);
        assert!(r[0].origin.layer.is_none() && !r[0].closed);
        // doppelte und ungültige Punkte fallen weg, zu kurze Linien auch
        let r = join(&[line(&[[1.0, 1.0], [1.0, 1.0], [f64::NAN, 0.0]], "x", "")], 0.01);
        assert!(r.is_empty());
    }
}
