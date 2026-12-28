//! MANDALA IN EINER FORM: Das runde Mandala wird so groß gerechnet, dass es Herz, Stern oder Haus ganz bedeckt. Was über den Rand
//! hinausragt, wird abgeschnitten, und schmale Reste fallen weg. Mitte = Mitte des größten Kreises, der in die Form passt.
use crate::flatkit::{area_of, common, tidy_by, XY};
use crate::polyoffset::{offset_polygon, polygon_area};

/// Umriss, dessen größeres Maß `d` ist, und der Ø des runden Mandalas dahinter
pub fn frame(id: &str, d: f64, web: f64) -> Option<(Vec<XY>, f64)> {
    let r = crate::contours::contour(id, d)?;
    let far = r.iter().map(|q| q[0].hypot(q[1])).fold(0.0, f64::max);
    Some((r, 2.0 * far + 4.0 * web))
}
/// Löcher des Mandalas innerhalb der Form; `rim` bleibt als Rand stehen
pub fn holes(ring: &[XY], list: &[Vec<XY>], rim: f64) -> Vec<Vec<XY>> {
    let Some(inner) = offset_polygon(ring, -rim, 0.02).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())) else { return vec![] };
    let within = |h: &[XY]| h.iter().all(|q| crate::polyoffset::point_in_poly(q[0], q[1], &inner));
    let mut out = vec![];
    for h in list {
        if within(h) {
            out.push(h.clone());
            continue;
        }
        for p in common(area_of(h.clone()), area_of(inner.clone())).unwrap_or_default() {
            // hinein und wieder heraus: dünne Zipfel und Splitter bleiben dabei weg, Ecken werden rund
            let s = (0.4 * rim).clamp(0.6, 2.0);
            for q in offset_polygon(&p[0], -s, 0.02) {
                out.extend(offset_polygon(&q, s, 0.02).into_iter().map(|q| tidy_by(q, 0.3)).filter(|q| q.len() > 2 && polygon_area(q).abs() > 6.0 * s * s));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{closed, thinnest, wood};
    use crate::generators::{mandala, MandalaOptions};

    #[test]
    fn every_form_is_filled_and_stays_in_one_piece() {
        for id in crate::contours::ALL {
            for (d, web, motif, center) in [(150.0, 2.0, "mixed", "flower"), (300.0, 3.0, "petal", "star"), (90.0, 1.5, "diamond", "hole")] {
                let (ring, big) = frame(id, d, web).unwrap();
                let m = mandala(&MandalaOptions { d: big, n: 12.0, rings: 4.0, web, edge: "round".into(), center: center.into(), seed: 1.0, motif: Some(motif.into()) });
                let all: Vec<Vec<XY>> = m.holes.iter().map(|h| h.iter().map(|q| [q.x, q.y]).collect()).collect();
                let got = holes(&ring, &all, 2.0 * web);
                assert!(got.len() > 20, "{id} {d}: {}", got.len());
                let mut p = vec![closed(ring.clone())];
                p.extend(got.into_iter().map(closed));
                let a = vec![p];
                let full = wood(&area_of(ring));
                // durchbrochen, aber noch genug Holz
                assert!(wood(&a) > 0.3 * full && wood(&a) < 0.93 * full, "{id} {d}: {}", wood(&a) / full);
                let thin = thinnest(&a).map_or(9.0, |t| t.0);
                assert!(thin > 0.55 * web, "{id} {d}: {thin}");
            }
        }
    }
}
