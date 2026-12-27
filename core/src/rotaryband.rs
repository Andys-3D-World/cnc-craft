//! BLAUES BAND DER DREHACHSE AUF DEM BETT (drawRotaryBand in rotary.ts): der Bereich, der einmal um das Teil herum passt.
//! Alles in mm auf dem Bett. Gezeichnet wird in native/src/bandview.rs, gerechnet wie der G-Code (rotarystock.rs, rotarywrap.rs).
use crate::rotarystock::{bend, cone_center, cone_radius, faces, is_prism, perimeter, RotaryStock};
use std::f64::consts::PI;

pub type P = [f64; 2];

/// Eine Fläche eines eckigen Teils: Nummer ab 1, A-Winkel im G-Code, ebener Teil von–bis (rundherum)
#[derive(Clone, Debug, PartialEq)]
pub struct FaceMark {
    pub k: usize,
    pub a: f64,
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Band {
    /// die getönte Fläche: vier Ecken der Reihe nach
    pub area: Vec<P>,
    /// kräftiger getönt: der Bogen jeder Ecke, wenn Schnitte um die Ecken laufen dürfen
    pub corners: Vec<Vec<P>>,
    /// gestrichelt: Rand des Bands und Kanten zwischen den Flächen
    pub edges: Vec<[P; 2]>,
    /// Kegel: Mitte des Bands, liegt bei A 0 oben
    pub middle: Option<[P; 2]>,
    pub faces: Vec<FaceMark>,
    /// Stelle für die Beschriftung (rund und Kegel): Anfang des Teils, oberer Rand des Bands
    pub top: P,
}

/// Punkt auf dem Bett: `a` entlang der Achse, `u` rundherum
pub fn at(along_y: bool, a: f64, u: f64) -> P {
    if along_y { [u, a] } else { [a, u] }
}

/// `len` = Bett entlang der Drehachse. Ohne brauchbare Maße: kein Band
pub fn band(s: &RotaryStock, along_y: bool, reverse: bool, len: f64) -> Option<Band> {
    let p = |a: f64, u: f64| at(along_y, a, u);
    let strip = |u0: f64, u1: f64| vec![p(0.0, u0), p(len, u0), p(len, u1), p(0.0, u1)];
    let across = |u: f64| [p(0.0, u), p(len, u)];
    let full = perimeter(s);
    if !(full.is_finite() && full > 0.0 && len > 0.0) {
        return None;
    }
    if s.shape == "cone" {
        let (l, c) = (s.cone_len, cone_center(s));
        let (h0, h1) = (PI * cone_radius(s, 0.0), PI * cone_radius(s, l));
        if ![l, c, h0, h1].iter().all(|v| v.is_finite()) {
            return None;
        }
        let area = vec![p(0.0, c - h0), p(l, c - h1), p(l, c + h1), p(0.0, c + h0)];
        let edges = (0..4).map(|i| [area[i], area[(i + 1) % 4]]).collect();
        return Some(Band { area, edges, middle: Some([p(0.0, c), p(l, c)]), top: p(0.0, c + h0), ..Band::default() });
    }
    let mut b = Band { area: strip(0.0, full), edges: vec![across(0.0), across(full)], top: p(0.0, full), ..Band::default() };
    if is_prism(s) {
        let arc = bend(s) * PI / 2.0;
        let sign = if along_y != reverse { -1.0 } else { 1.0 };
        let fs = faces(s);
        for (i, f) in fs.iter().enumerate() {
            b.faces.push(FaceMark { k: i + 1, a: f.angle * sign + 0.0, from: f.start, to: f.end - arc });
            if arc > 0.0 {
                b.corners.push(strip(f.end - arc, f.end));
            } else if i > 0 {
                b.edges.push(across(f.start));
            }
        }
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock(v: serde_json::Value) -> RotaryStock {
        serde_json::from_value(v).unwrap()
    }
    fn near(a: P, b: P) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    #[test]
    fn a_round_part_unrolls_to_its_circumference() {
        let s = stock(serde_json::json!({ "shape": "round", "diameter": 100 }));
        let b = band(&s, false, false, 400.0).unwrap();
        assert!(near(b.area[0], [0.0, 0.0]) && near(b.area[2], [400.0, 314.159]), "{:?}", b.area);
        assert_eq!((b.edges.len(), b.faces.len(), b.corners.len(), b.middle), (2, 0, 0, None));
        // entlang Y steht das Band senkrecht
        let b = band(&s, true, false, 400.0).unwrap();
        assert!(near(b.area[2], [314.159, 400.0]) && near(b.top, [314.159, 0.0]));
        // unbrauchbare Maße: nichts zeichnen
        assert_eq!(band(&stock(serde_json::json!({ "shape": "round" })), false, false, 400.0), None);
        assert_eq!(band(&s, false, false, 0.0), None);
    }

    #[test]
    fn faces_lie_side_by_side_with_the_angle_of_the_gcode() {
        let s = stock(serde_json::json!({ "shape": "rect", "width": 60, "height": 40 }));
        let b = band(&s, false, false, 300.0).unwrap();
        assert_eq!(b.faces.iter().map(|f| (f.k, f.a, f.from, f.to)).collect::<Vec<_>>(), [(1, 0.0, 0.0, 60.0), (2, 90.0, 60.0, 100.0), (3, 180.0, 100.0, 160.0), (4, 270.0, 160.0, 200.0)]);
        assert_eq!((b.edges.len(), b.corners.len()), (5, 0));
        // andere Lage oder umgekehrte Richtung dreht andersherum, beides zusammen wieder wie am Anfang
        let a2 = |y, r| band(&s, y, r, 300.0).unwrap().faces[1].a;
        assert_eq!([a2(false, false), a2(true, false), a2(false, true), a2(true, true)], [90.0, -90.0, -90.0, 90.0]);
        let zero = band(&s, true, false, 300.0).unwrap().faces[0].a;
        assert!(zero == 0.0 && zero.is_sign_positive());
    }

    #[test]
    fn rounded_corners_are_strips_between_the_faces() {
        let s = stock(serde_json::json!({ "shape": "rect", "width": 60, "height": 40, "around": true, "corner": 6 }));
        let b = band(&s, false, false, 300.0).unwrap();
        let arc = 3.0 * PI;
        assert_eq!((b.corners.len(), b.edges.len()), (4, 2));
        assert!((b.faces[0].to - 48.0).abs() < 1e-9 && near(b.corners[0][0], [0.0, 48.0]) && near(b.corners[0][2], [300.0, 48.0 + arc]));
        // der letzte Bogen endet am Rand des Bands
        assert!(near(b.corners[3][3], b.top) && (b.top[1] - perimeter(&s)).abs() < 1e-9);
    }

    #[test]
    fn a_cone_gets_narrower_with_its_diameter() {
        let s = stock(serde_json::json!({ "shape": "cone", "d0": 60, "d1": 30, "coneLen": 100 }));
        let b = band(&s, false, false, 300.0).unwrap();
        let wide = |i: usize, j: usize| (b.area[j][1] - b.area[i][1]).abs();
        assert!((wide(0, 3) - PI * 60.0).abs() < 1e-3 && (wide(1, 2) - PI * 30.0).abs() < 1e-3);
        assert!(b.area[1][0] == 100.0 && b.edges.len() == 4 && b.middle.is_some());
    }
}
