//! FORMEN FÜR DAS ETIKETT: Schild mit geraden, schrägen oder eingezogenen Ecken, Preisschild, Wegweiser, Banner … und jeder Umriss aus
//! contours.rs. Dazu die Plätze für die Löcher und das freie Feld für den Text. Ringe ohne doppelten Endpunkt, gegen den
//! Uhrzeiger, Mitte bei (0, 0). Das Rechteck rechnet weiter smallparts.rs, dort hat sich nichts geändert.
use crate::contours::{contour, field_clear, settled, ALL};
use crate::flatkit::{circle, filleted, round_rect, XY};
use crate::motifs::{bounds, gap};
use std::f64::consts::PI;

/// Formen, die es nur hier gibt; dahinter kommen alle Umrisse
pub const OWN: [&str; 11] = ["rect", "pill", "round", "chamfer", "ticket", "tag", "arrow", "arrowLeft", "banner", "plaque", "scallop"];

/// wirkt der Eckenradius bei dieser Form?
pub fn has_corners(shape: &str) -> bool {
    matches!(shape, "rect" | "chamfer" | "ticket" | "tag" | "arrow" | "arrowLeft" | "banner")
}
/// Figur aus contours.rs: Die Höhe ergibt sich aus der Breite
pub fn is_figure(shape: &str) -> bool {
    ALL.contains(&shape)
}

/// Rechteck (±w, ±h) mit eingezogenen runden Ecken
pub fn ticket(w: f64, h: f64, r: f64) -> Vec<XY> {
    let r = r.min(0.8 * w.min(h));
    if r < 0.1 {
        return vec![[-w, -h], [w, -h], [w, h], [-w, h]];
    }
    let n = ((2.0 * r).ceil() as usize).max(8);
    [([w, -h], PI), ([w, h], 1.5 * PI), ([-w, h], 2.0 * PI), ([-w, -h], 2.5 * PI)]
        .iter()
        .flat_map(|&(c, from)| (0..=n).map(move |i| from - PI / 2.0 * i as f64 / n as f64).map(move |a| [c[0] + r * a.cos(), c[1] + r * a.sin()]))
        .collect()
}
/// Rechteck (±w, ±h) mit schräg abgeschnittenen Ecken
pub fn chamfer(w: f64, h: f64, c: f64) -> Vec<XY> {
    let c = c.min(0.9 * w.min(h));
    if c < 0.1 {
        return vec![[-w, -h], [w, -h], [w, h], [-w, h]];
    }
    vec![[-w + c, -h], [w - c, -h], [w, -h + c], [w, h - c], [w - c, h], [-w + c, h], [-w, h - c], [-w, -h + c]]
}

/// Umriss des Etiketts, `width` × `height` groß (Figuren: so breit wie `width`). None beim Rechteck und bei Unbekanntem
pub fn outline(shape: &str, width: f64, height: f64, radius: f64) -> Option<Vec<XY>> {
    let (w, h) = (width / 2.0, height / 2.0);
    let r = radius.max(0.0);
    // spitze Ecken nur wenig runden, sonst wird das Schild kürzer als eingestellt
    let round = |p: &[XY], sharp: &dyn Fn(XY) -> bool| filleted(&p.iter().map(|q| (*q, if sharp(*q) { r.min(0.12 * h) } else { r })).collect::<Vec<_>>());
    // … und wieder genau so breit machen
    let all = |p: &[XY], sharp: &dyn Fn(XY) -> bool| -> Vec<XY> {
        let q = round(p, sharp);
        let b = bounds(&q);
        q.into_iter().map(|q| [(q[0] - b[0]) * width / (b[2] - b[0]) - w, q[1]]).collect()
    };
    Some(match shape {
        "pill" => round_rect(-w, -h, w, h, w.min(h)),
        "round" => circle([0.0; 2], w.max(h)).into_iter().map(|q| [q[0] * w / w.max(h), q[1] * h / w.max(h)]).collect(),
        "chamfer" => chamfer(w, h, r),
        "ticket" => ticket(w, h, r),
        "tag" => {
            let l = (0.6 * h).min(0.5 * w);
            all(&[[-w + l, -h], [w, -h], [w, h], [-w + l, h], [-w, 0.4 * h], [-w, -0.4 * h]], &|_| false)
        }
        "arrow" | "arrowLeft" => {
            let l = h.min(0.8 * w);
            let p = [[-w, -h], [w - l, -h], [w, 0.0], [w - l, h], [-w, h]];
            all(&if shape == "arrow" { p } else { p.map(|q| [-q[0], -q[1]]) }, &|q| q[1] == 0.0)
        }
        "banner" => {
            let l = (0.7 * h).min(0.3 * w);
            all(&[[-w, -h], [w, -h], [w - l, 0.0], [w, h], [-w, h], [-w + l, 0.0]], &|_| true)
        }
        "plaque" => {
            // Kasten in der Mitte, links und rechts ein Ohr mit schrägen Seiten
            let (e, r) = ((0.5 * h).min(0.25 * w), 0.12 * h);
            let half = [([w - e, -h], r), ([w - e, -0.62 * h], r), ([w, -0.24 * h], 2.0 * r), ([w, 0.24 * h], 2.0 * r), ([w - e, 0.62 * h], r), ([w - e, h], r)];
            filleted(&half.iter().copied().chain(half.iter().map(|(q, r)| ([-q[0], -q[1]], *r))).collect::<Vec<_>>())
        }
        "scallop" => {
            let d = (0.13 * w.min(h)).clamp(0.8, 8.0);
            crate::smallparts::bump_rect(w - d, h - d, d, 2.6 * d, crate::smallparts::prof_petal)
        }
        _ => {
            let c = contour(shape, 200.0)?;
            let b = bounds(&c);
            contour(shape, 200.0 * width / (b[2] - b[0]))?
        }
    })
}

/// Plätze für `n` Löcher (0–2), jede Mitte mindestens `near` vom Rand: beim Schild links und rechts auf halber Höhe, bei Figuren
/// oben (eins in der Mitte, zwei nebeneinander). Leer, wenn sie nicht passen
pub fn holes(shape: &str, ring: &[XY], n: usize, near: f64) -> Vec<XY> {
    let b = bounds(ring);
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let free = |q: XY| gap(ring, q) >= near - 1e-6;
    let down = |x: f64| (0..=400).map(|i| b[3] - h * i as f64 / 400.0).find(|&y| free([x, y]) && free([-x, y]));
    if !is_figure(shape) {
        let from = |s: f64| (0..=500).map(|i| s * (w / 2.0 - w / 2.0 * i as f64 / 500.0)).map(|x| [x, 0.0]).find(|&q| free(q) && q[0].abs() >= near);
        return match n {
            0 => vec![],
            1 => from(-1.0).into_iter().collect(),
            _ => from(-1.0).zip(from(1.0)).map(|(a, b)| vec![a, b]).unwrap_or_default(),
        };
    }
    match n {
        0 => vec![],
        1 => down(0.0).map(|y| vec![[0.0, y]]).unwrap_or_default(),
        _ => (10..=40)
            .map(|k| w * k as f64 / 100.0)
            .filter(|x| *x >= near)
            .filter_map(|x| down(x).map(|y| (x, y)))
            .max_by(|a, b| (a.1 + 0.5 * a.0).total_cmp(&(b.1 + 0.5 * b.0)))
            .map(|(x, y)| vec![[-x, y], [x, y]])
            .unwrap_or_default(),
    }
}

/// das größte freie Feld für den Text, `rim` vom Rand und neben den Löchern (`r` = ihr Radius)
pub fn text_field(shape: &str, ring: &[XY], spots: &[XY], r: f64, rim: f64) -> Option<[f64; 4]> {
    let keep: Vec<(XY, f64)> = spots.iter().map(|q| (*q, r + 1.0)).collect();
    let b = bounds(ring);
    if is_figure(shape) {
        return field_clear(ring, 0.0, 2.4, rim, &keep).map(|f| settled(ring, f, rim, &keep));
    }
    let x0 = spots.iter().filter(|q| q[0] < 0.0).map(|q| q[0] + r + 1.0).fold(b[0] + rim, f64::max);
    let x1 = spots.iter().filter(|q| q[0] > 0.0).map(|q| q[0] - r - 1.0).fold(b[2] - rim, f64::min);
    let (w, high) = (x1 - x0, b[3] - b[1] - 2.0 * rim);
    if w <= 0.0 || high <= 0.0 {
        return None;
    }
    // von der Mitte aus nach außen: gleich gut bleibt die Mitte
    let mut best: Option<[f64; 4]> = None;
    for k in 0..=12 {
        let mid = (x0 + x1) / 2.0 + w * [1.0, -1.0][k % 2] * 0.03 * k.div_ceil(2) as f64;
        if let Some(f) = field_clear(ring, mid, w / high, rim, &keep) {
            if best.is_none_or(|b| f[3] - f[1] > b[3] - b[1] + 0.1) {
                best = Some(f);
            }
        }
    }
    best.map(|f| settled(ring, f, rim, &keep))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{area_of, material, thinnest, union, wood};

    /// every shape: one ring as wide (and high) as asked, no crossing, nothing thin
    #[test]
    fn every_label_is_solid_and_sized() {
        for shape in OWN.iter().skip(1).chain(&ALL) {
            for (w, h, r) in [(80.0, 30.0, 4.0), (60.0, 60.0, 0.0), (300.0, 100.0, 20.0), (30.0, 12.0, 200.0)] {
                let p = outline(shape, w, h, r).unwrap();
                let b = bounds(&p);
                assert!((b[2] - b[0] - w).abs() < 0.03 * w, "{shape} {w}: {b:?}");
                assert!(is_figure(shape) || (b[3] - b[1] - h).abs() < 0.05 * h, "{shape} {h}: {b:?}");
                let m = area_of(p.clone());
                assert!(material(&m) > 0.0 && crate::polyoffset::polygon_area(&p) > 0.0, "{shape}");
                let u = union(m.clone(), &[]).unwrap();
                assert_eq!((u.len(), u[0].len()), (1, 1), "{shape} {w}");
                assert!((wood(&u) - wood(&m)).abs() < 1e-6 * w * w, "{shape}");
                assert!(thinnest(&m).is_none_or(|t| t.0 > 0.03 * w.min(h)), "{shape} {w} {h} {r}: {:?}", thinnest(&m));
            }
        }
        assert!(outline("rect", 80.0, 30.0, 4.0).is_none() && outline("nope", 80.0, 30.0, 4.0).is_none());
        // by hand: corners cut off by 4 mm, and a quarter circle of 4 mm taken out of each corner
        assert_eq!(outline("chamfer", 80.0, 30.0, 4.0).unwrap()[1..3], [[36.0, -15.0], [40.0, -11.0]]);
        let t = area_of(outline("ticket", 80.0, 30.0, 4.0).unwrap());
        assert!((wood(&t) - (2400.0 - PI * 16.0)).abs() < 0.5, "{}", wood(&t));
    }

    /// holes keep their distance from the edge, the text keeps away from both
    #[test]
    fn holes_and_text_have_room() {
        for shape in OWN.iter().skip(1).chain(&ALL) {
            let p = outline(shape, 80.0, 30.0, 4.0).unwrap();
            for n in 0..3 {
                let (r, near) = (2.0, 5.0);
                let s = holes(shape, &p, n, near);
                assert_eq!(s.len(), n, "{shape}");
                assert!(s.iter().all(|q| gap(&p, *q) > near - 1e-3), "{shape} {n} {s:?}");
                if n == 2 {
                    assert!(s[1][0] - s[0][0] > 9.9 && (s[0][1] - s[1][1]).abs() < 1e-9, "{shape} {s:?}");
                }
                let f = text_field(shape, &p, &s, r, 3.0).unwrap_or_else(|| panic!("{shape} {n}: no text"));
                assert!(f[2] - f[0] > 19.0 && f[3] - f[1] > 7.0, "{shape} {n}: {f:?}");
                for q in [[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]] {
                    assert!(gap(&p, q) > 2.99, "{shape} {n} {f:?}");
                }
                assert!(s.iter().all(|q| (q[0] - q[0].clamp(f[0], f[2])).hypot(q[1] - q[1].clamp(f[1], f[3])) > r + 0.99), "{shape} {n} {f:?} {s:?}");
            }
        }
        // by hand: in a plain shape the text sits exactly in the middle, not at the bottom
        for (shape, h) in [("chamfer", 45.0), ("plaque", 45.0), ("pill", 30.0), ("ticket", 60.0)] {
            let p = outline(shape, 120.0, h, 4.0).unwrap();
            let s = holes(shape, &p, 2, 5.0);
            let f = text_field(shape, &p, &s, 2.0, 3.0).unwrap();
            assert!((f[1] + f[3]).abs() < 0.06 * h && (f[0] + f[2]).abs() < 0.1, "{shape}: {f:?}");
        }
        // too small for the hole: none at all, the window says so
        assert!(holes("pill", &outline("pill", 20.0, 6.0, 0.0).unwrap(), 1, 5.0).is_empty());
    }

    #[test]
    #[ignore = "writes a picture: SHEET=file.svg"]
    fn sheet_of_labels() {
        let one = |shape: &str, n: usize| {
            let p = outline(shape, 80.0, 30.0, 4.0).unwrap();
            let s = holes(shape, &p, n, 5.0);
            let f = text_field(shape, &p, &s, 2.0, 3.0).unwrap();
            let m = crate::flatkit::cut(area_of(p), &s.iter().map(|q| area_of(circle(*q, 2.0))).collect::<Vec<_>>()).unwrap();
            (m, crate::flatkit::rect(f[0], f[1], f[2], f[3]))
        };
        let l: Vec<_> = OWN.iter().skip(1).chain(&ALL).flat_map(|s| [one(s, 1), one(s, 2)]).collect();
        crate::flatkit::sheet(&std::env::var("SHEET").unwrap(), &l);
    }
}
