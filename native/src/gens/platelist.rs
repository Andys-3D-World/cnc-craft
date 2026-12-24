//! Teile aus Platten aufs Bett legen: drehen, was nur gedreht passt, Reihe für Reihe, volle Betten nebeneinander.
use super::slat_wall::{beds_side_by_side, upright_if_needed};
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
pub fn lay(list: Vec<(Vec<Line>, String)>, bed: XY) -> Laid {
    let turn = |w: f64, h: f64| (w > bed[0] || h > bed[1]) && h <= bed[0] && w <= bed[1];
    let list: Vec<(Vec<Line>, (f64, f64), String)> = list
        .into_iter()
        .filter(|(l, _)| l.iter().any(|l| l.pts.len() > 1))
        .map(|(l, name)| {
            let b = span(&l);
            let (l, size) = upright_if_needed(l, b, turn(b[2] - b[0], b[3] - b[1]));
            (l, size, name)
        })
        .collect();
    let sizes: Vec<(f64, f64)> = list.iter().map(|q| q.1).collect();
    let (at, beds) = beds_side_by_side(&sizes, bed);
    let big = sizes.iter().filter(|q| q.0 > bed[0] + 1e-6 || q.1 > bed[1] + 1e-6).count();
    let parts = list
        .into_iter()
        .zip(&at)
        .map(|((lines, _, label), d)| Part { lines: lines.into_iter().map(|l| Line { pts: l.pts.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect(), ..l }).collect(), label })
        .collect();
    Laid { parts, beds, big }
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
}
