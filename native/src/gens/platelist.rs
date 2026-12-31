//! Teile aus Platten aufs Bett legen: drehen, was nur gedreht passt, Reihe für Reihe, volle Betten nebeneinander.
use super::slat_wall::{beds_side_by_side, upright_if_needed, GAP};
use super::{Line, Part, XY};

pub struct Laid {
    pub parts: Vec<Part>,
    /// gebrauchte Betten und Teile, die größer als ein Bett sind
    pub beds: usize,
    pub big: usize,
}
fn span(lines: &[Line]) -> [f64; 4] {
    lines.iter().flat_map(|l| &l.pts).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}
/// Dichter als Reihe für Reihe: große Teile zuerst, jedes in den freien Rest, der am besten passt.
/// Dreht ein Teil um 90°, wenn es so besser passt (zweiter Wert). Nur für Teile, die einzeln auf das Bett passen.
fn packed(sizes: &[(f64, f64)], bed: XY) -> (Vec<XY>, Vec<bool>, usize) {
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|a, b| (sizes[*b].0 * sizes[*b].1).total_cmp(&(sizes[*a].0 * sizes[*a].1)));
    // freie Rechtecke je Bett (dürfen sich überdecken); der Abstand gehört rechts und oben zu jedem Teil
    let mut free: Vec<Vec<[f64; 4]>> = vec![];
    let (mut at, mut turned) = (vec![[0.0; 2]; sizes.len()], vec![false; sizes.len()]);
    for i in order {
        let size = |turn: bool| if turn { (sizes[i].1 + GAP, sizes[i].0 + GAP) } else { (sizes[i].0 + GAP, sizes[i].1 + GAP) };
        // der Platz, an dem am wenigsten übrig bleibt; ungedreht, wenn beides gleich gut passt
        let best = |list: &Vec<[f64; 4]>| {
            let mut best: Option<(f64, XY, bool)> = None;
            for turn in [false, true] {
                let (w, h) = size(turn);
                for r in list {
                    let rest = (r[2] - r[0] - w).min(r[3] - r[1] - h);
                    if rest >= -1e-6 && best.is_none_or(|b| rest < b.0 - 1e-6) {
                        best = Some((rest, [r[0], r[1]], turn));
                    }
                }
            }
            best.map(|b| (b.1, b.2))
        };
        let (k, (p, turn)) = free.iter().enumerate().find_map(|(k, l)| best(l).map(|p| (k, p))).unwrap_or_else(|| {
            free.push(vec![[0.0, 0.0, bed[0] + GAP, bed[1] + GAP]]);
            let n = free.len() - 1;
            (n, best(&free[n]).unwrap_or_default())
        });
        let (w, h) = size(turn);
        turned[i] = turn;
        at[i] = [p[0] + k as f64 * (bed[0] + 4.0 * GAP), p[1]];
        let q = [p[0], p[1], p[0] + w, p[1] + h];
        let mut rest: Vec<[f64; 4]> = vec![];
        for r in &free[k] {
            if q[0] >= r[2] - 1e-6 || q[2] <= r[0] + 1e-6 || q[1] >= r[3] - 1e-6 || q[3] <= r[1] + 1e-6 {
                rest.push(*r);
                continue;
            }
            rest.extend([[r[0], r[1], q[0], r[3]], [q[2], r[1], r[2], r[3]], [r[0], r[1], r[2], q[1]], [r[0], q[3], r[2], r[3]]].into_iter().filter(|n| n[2] - n[0] > 1.0 && n[3] - n[1] > 1.0));
        }
        let within = |a: &[f64; 4], b: &[f64; 4]| a[0] >= b[0] - 1e-9 && a[1] >= b[1] - 1e-9 && a[2] <= b[2] + 1e-9 && a[3] <= b[3] + 1e-9;
        free[k] = (0..rest.len()).filter(|&a| !(0..rest.len()).any(|b| a != b && within(&rest[a], &rest[b]) && (b < a || !within(&rest[b], &rest[a])))).map(|a| rest[a]).collect();
    }
    (at, turned, free.len())
}
pub fn lay(list: Vec<(Vec<Line>, String)>, bed: XY) -> Laid {
    let turn = |w: f64, h: f64| (w > bed[0] || h > bed[1]) && h <= bed[0] && w <= bed[1];
    let mut list: Vec<(Vec<Line>, (f64, f64), String)> = list
        .into_iter()
        .filter(|(l, _)| l.iter().any(|l| l.pts.len() > 1))
        .map(|(l, name)| {
            let b = span(&l);
            let (l, size) = upright_if_needed(l, b, turn(b[2] - b[0], b[3] - b[1]));
            (l, size, name)
        })
        .collect();
    let sizes: Vec<(f64, f64)> = list.iter().map(|q| q.1).collect();
    let (mut at, mut beds) = beds_side_by_side(&sizes, bed);
    let big = sizes.iter().filter(|q| q.0 > bed[0] + 1e-6 || q.1 > bed[1] + 1e-6).count();
    if beds > 1 && big == 0 {
        let p = packed(&sizes, bed);
        if p.2 < beds {
            (at, beds) = (p.0, p.2);
            for (q, _) in list.iter_mut().zip(p.1).filter(|q| q.1) {
                let (w, h) = q.1;
                (q.0, q.1) = upright_if_needed(std::mem::take(&mut q.0), [0.0, 0.0, w, h], true);
            }
        }
    }
    let parts = list
        .into_iter()
        .zip(&at)
        .map(|((lines, _, label), d)| Part { lines: lines.into_iter().map(|l| Line { pts: l.pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), ..l }).collect(), label })
        .collect();
    Laid { parts, beds, big }
}
/// Wie viele Betten brauchen Teile dieser Größen etwa? None: eins ist größer als das Bett
pub fn beds_for(sizes: &[(f64, f64)], bed: XY) -> Option<usize> {
    let fits = |q: &(f64, f64)| (q.0 <= bed[0] && q.1 <= bed[1]) || (q.1 <= bed[0] && q.0 <= bed[1]);
    sizes.iter().all(fits).then(|| packed(sizes, bed).2)
}
/// Hinweise, wenn nicht alles auf ein Bett passt
pub fn bed_warnings(tx: &crate::texts::Texts, l: &Laid) -> Vec<String> {
    if l.big > 0 {
        vec![tx.tv("pls.big", &[("n", l.big.to_string())])]
    } else if l.beds > 1 {
        vec![tx.tv("sw.warn.bed", &[("n", l.beds.to_string())])]
    } else {
        vec![]
    }
}
/// Zahl ohne Komma für ein Feld, das intern eine Anzahl ist
pub fn count(ui: &mut eframe::egui::Ui, label: String, v: &mut usize, min: usize, max: usize) {
    let mut f = *v as f64;
    super::num(ui, label, &mut f, min as f64, max as f64, 1.0, "");
    *v = f.round().clamp(min as f64, max as f64) as usize;
}
pub fn take_count(s: &serde_json::Value, k: &str, v: &mut usize, min: usize, max: usize) {
    let mut f = *v as f64;
    super::take_num(s, k, &mut f, min as f64, max as f64);
    *v = f.round() as usize;
}
/// Fläche als Platte für die 3D-Ansicht: `at` = Lage, `tint` = eigene Farbe
pub fn panels(name: &str, area: &crate::polyclip::Multi, at: &serde_json::Value, tint: Option<[u8; 3]>, marks: &[Vec<XY>]) -> Vec<serde_json::Value> {
    use serde_json::json;
    let pj = |r: &[XY]| {
        let n = if r.len() > 1 && r[0] == r[r.len() - 1] { r.len() - 1 } else { r.len() };
        serde_json::Value::Array(r[..n].iter().map(|q| json!({ "x": q[0], "y": q[1] })).collect())
    };
    area.iter()
        .filter_map(|p| Some((p.first()?, &p[1..])))
        .map(|(outer, holes)| {
            let mut v = json!({ "name": name, "pts": pj(outer), "holes": holes.iter().map(|h| pj(h)).collect::<Vec<_>>(), "at": at });
            if let Some(c) = tint {
                v["tint"] = json!(c);
            }
            if !marks.is_empty() {
                v["marks"] = marks.iter().map(|m| pj(m)).collect::<Vec<_>>().into();
                v["marksTop"] = true.into();
            }
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plate(w: f64, h: f64) -> (Vec<Line>, String) {
        (vec![Line::closed(vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], "outside")], String::new())
    }
    /// auch Teile, die größer als das Bett sind, liegen nie übereinander
    #[test]
    fn large_parts_never_overlap() {
        for bed in [[300.0, 300.0], [400.0, 200.0], [1000.0, 1000.0]] {
            let l = lay([(416.0, 320.0), (416.0, 320.0), (100.0, 50.0), (900.0, 40.0), (356.0, 348.0), (120.0, 290.0)].iter().map(|q| plate(q.0, q.1)).collect(), bed);
            let b: Vec<[f64; 4]> = l.parts.iter().map(|p| span(&p.lines)).collect();
            for (i, p) in b.iter().enumerate() {
                for q in &b[..i] {
                    assert!(p[0] >= q[2] - 1e-9 || q[0] >= p[2] - 1e-9 || p[1] >= q[3] - 1e-9 || q[1] >= p[3] - 1e-9, "{bed:?}: {p:?} {q:?}");
                }
            }
            assert_eq!(l.big > 0, bed[0] < 1000.0, "{bed:?}");
        }
    }
    /// dichter gepackt: nichts liegt übereinander oder neben dem Bett, und es werden weniger Betten
    #[test]
    fn many_parts_use_few_beds() {
        let sizes = [(78.0, 136.0), (80.0, 176.0), (176.0, 186.0), (176.0, 186.0), (78.0, 84.0), (78.0, 40.0), (78.0, 40.0), (70.0, 165.0), (78.0, 22.0)];
        for (bed, need) in [([300.0, 300.0], 2), ([400.0, 400.0], 1), ([300.0, 200.0], 3)] {
            let l = lay(sizes.iter().map(|q| plate(q.0, q.1)).collect(), bed);
            assert_eq!((l.beds, l.big, l.parts.len()), (need, 0, sizes.len()));
            assert!(beds_side_by_side(&sizes, bed).1 > need);
            let b: Vec<[f64; 4]> = l.parts.iter().map(|p| span(&p.lines)).collect();
            for (i, p) in b.iter().enumerate() {
                let (w, h) = (p[2] - p[0], p[3] - p[1]);
                let same = |a: f64, b: f64| (w - a).abs() < 1e-6 && (h - b).abs() < 1e-6;
                assert!(same(sizes[i].0, sizes[i].1) || same(sizes[i].1, sizes[i].0), "Reihenfolge");
                assert!(p[0] % (bed[0] + 4.0 * GAP) + w <= bed[0] + 1e-6 && p[1] >= 0.0 && p[3] <= bed[1] + 1e-6, "{p:?}");
                for q in &b[..i] {
                    assert!(p[0] >= q[2] + GAP - 1e-6 || q[0] >= p[2] + GAP - 1e-6 || p[1] >= q[3] + GAP - 1e-6 || q[1] >= p[3] + GAP - 1e-6, "{p:?} {q:?}");
                }
            }
        }
    }
}
