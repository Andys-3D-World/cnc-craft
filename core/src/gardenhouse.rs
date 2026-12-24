//! INSEKTENHOTEL UND FUTTERHAUS für den Garten: zwei gleiche Giebelplatten, dazwischen Boden, Seiten und Fächer mit Zapfen an beiden
//! Enden. Das Dach hat im First genau 90 Grad: So stoßen die beiden Bretter mit geraden Kanten aneinander und sitzen auf Zapfen
//! der Giebel, kein schräger Schnitt nötig.
//! * Insektenhotel: offene Fächer zum Füllen, die Rückwand ist zu.
//! * Futterhaus: vorn und hinten offen, rundum ein niedriger Rand gegen das Wegwehen.
//!
//! Lage: Breite = x, Tiefe = y (vorn 0), Höhe = z.
use crate::flatkit::{area_of, circle, cut, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub feeder: bool,
    /// Breite und Tiefe innen zwischen den Giebeln, Höhe bis zur Traufe
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    /// Dachüberstand vorn, hinten und an der Traufe
    pub eave: f64,
    /// Fächer (Insektenhotel) nebeneinander und übereinander
    pub cols: usize,
    pub rows: usize,
    /// Höhe des Randes (Futterhaus)
    pub rim: f64,
    /// Loch zum Aufhängen in der Rückwand (0 = ohne), Löcher im Boden für Regenwasser
    pub hang: f64,
    pub drain: bool,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct House {
    pub pieces: Vec<Piece>,
    /// ganze Höhe, Größe eines Fachs (Breite, Höhe), Tiefe zum Füllen
    pub high: f64,
    pub cell: XY,
    /// Fächer sind zu klein für die Öffnungen
    pub tight: bool,
}

pub fn house(o: &Opts) -> Result<House, String> {
    let (w, d, h, t) = (o.w, o.d, o.h, o.t);
    let mid = w / 2.0;
    let slope = w / std::f64::consts::SQRT_2;
    let inset = 1.2 * t;
    let lip = (0.6 * t).max(5.0);
    let mut out = House { high: h + mid + t * std::f64::consts::SQRT_2, ..Default::default() };
    // --- was zwischen den Giebeln steckt: waagerecht (x0, x1, Unterkante) oder senkrecht (Außenkante links, z0, z1)
    let floor_z = inset;
    let mut flat: Vec<(&'static str, f64, f64, f64)> = vec![("houseFloor", inset, w - inset, floor_z)];
    let mut upright: Vec<(&'static str, f64, f64, f64)> = vec![];
    let mut open: Vec<Vec<XY>> = vec![];
    let z0 = floor_z + t;
    let (xi0, xi1) = (inset + t, w - inset - t);
    // Eine Öffnung lässt um das Fach einen Rand `lip` stehen; Ecken innen rund
    let r = (o.tool / 2.0 + 0.2).max(3.0);
    if o.feeder {
        let z1 = z0 + o.rim;
        upright.extend([("houseSide", inset, z0, z1), ("houseSide", w - inset - t, z0, z1)]);
        // Eingang: über dem Rand, oben halbrund bis ins Dach
        let (a, b, z) = (xi0 + lip, xi1 - lip, z1 + lip * 0.4);
        let rr = (b - a) / 2.0;
        // die Mitte des Bogens liegt so tief, dass er überall `2 t` vom Dach wegbleibt
        let zc = h.min(h + mid - (rr + 2.0 * t) * std::f64::consts::SQRT_2);
        let mut p = vec![[a, z], [b, z]];
        p.extend((0..=40).map(|i| std::f64::consts::PI * i as f64 / 40.0).map(|q| [mid + rr * q.cos(), zc.max(z + 1.0) + rr * q.sin()]));
        out.cell = [b - a, zc + rr - z];
        out.tight = b - a < 40.0 || zc < z + 10.0;
        open.push(soften(&p, r, 0.0));
    } else {
        // Seiten bis unter das Dach, ein Zwischenboden an der Traufe, darüber das Fach im Giebel
        upright.extend([("houseSide", inset, z0, h + inset - 0.5), ("houseSide", w - inset - t, z0, h + inset - 0.5)]);
        let (rows, cols) = (o.rows.max(1), o.cols.max(1));
        let top = h - t;
        let ch = (top - z0 - (rows - 1) as f64 * t) / rows as f64;
        let cw = (xi1 - xi0 - (cols - 1) as f64 * t) / cols as f64;
        out.cell = [cw, ch];
        out.tight = cw < 2.0 * lip + 15.0 || ch < 2.0 * lip + 15.0;
        for k in 0..rows {
            let z = z0 + k as f64 * (ch + t);
            flat.push(("houseShelf", xi0, xi1, z + ch));
            for i in 0..cols {
                let x = xi0 + i as f64 * (cw + t);
                if i > 0 {
                    upright.push(("houseDivider", x - t, z, z + ch));
                }
                if !out.tight {
                    open.push(round_rect(x + lip, z + lip, x + cw - lip, z + ch - lip, r));
                }
            }
        }
        // Dreieck im Giebel: überall 2 t vom Dach und `lip` über dem Zwischenboden
        let (z, e) = (h + lip, 2.0 * t * std::f64::consts::SQRT_2);
        let half = h + mid - e - z;
        if half > 18.0 {
            let half = half.min(mid - xi0 - lip * 0.5);
            open.push(soften(&[[mid - half, z], [mid + half, z], [mid, z + half]], r, 0.0));
        }
    }
    // --- Giebel mit Zapfen fürs Dach
    let body = area_of(vec![[0.0, 0.0], [w, 0.0], [w, h], [mid, h + mid], [0.0, h]]);
    let up = tabs(slope, 160.0, t);
    let mut tn = tenons([w, h], [mid, h + mid], &up, t);
    tn.extend(tenons([mid, h + mid], [0.0, h], &up, t));
    let body = with_tenons(body, &tn, o.tool)?;
    let mut slots: Vec<Multi> = vec![];
    let along = |l: f64| tabs(l, 130.0, t);
    for (_, a, b, z) in &flat {
        slots.extend(mortises([*a, z + t / 2.0], false, &along(b - a), t, o.play, o.tool));
    }
    for (_, x, a, b) in &upright {
        slots.extend(mortises([x + t / 2.0, *a], true, &along(b - a), t, o.play, o.tool));
    }
    let closed = plate(body, &slots)?;
    let windows: Vec<Multi> = open.into_iter().map(area_of).collect();
    let front = cut(closed.clone(), &windows)?;
    let back = if o.feeder {
        front.clone()
    } else {
        let r = (o.hang / 2.0).max(o.tool / 2.0);
        if o.hang > 0.0 { cut(closed, &[area_of(circle([mid, h + mid - 2.6 * t - r - 4.0], r))])? } else { closed }
    };
    if o.feeder {
        out.pieces.push(Piece::new("houseGable", front, vec![Place::front([0.0, t, 0.0]), Place::front([0.0, 2.0 * t + d, 0.0])]));
    } else {
        out.pieces.push(Piece::new("houseFront", front, vec![Place::front([0.0, t, 0.0])]));
        out.pieces.push(Piece::new("houseBack", back, vec![Place::front([0.0, 2.0 * t + d, 0.0])]));
    }
    // --- Böden und Wände, gleiche Teile zusammen
    let mut add = |p: Piece| match out.pieces.iter_mut().find(|q| q.name == p.name && q.area == p.area) {
        Some(q) => q.at.extend(p.at),
        None => out.pieces.push(p),
    };
    for (name, a, b, z) in &flat {
        let l = b - a;
        let at = along(l);
        let mut tn = tenons([0.0, 0.0], [l, 0.0], &at, t);
        tn.extend(tenons([l, d], [0.0, d], &at, t));
        let mut m = with_tenons(crate::flatkit::rect(0.0, 0.0, l, d), &tn, o.tool)?;
        if *name == "houseFloor" && o.drain {
            let r = 3.0_f64.max(o.tool / 2.0);
            let spots = [[0.18, 0.25], [0.82, 0.25], [0.5, 0.5], [0.18, 0.75], [0.82, 0.75]];
            m = cut(m, &spots.map(|q| area_of(circle([l * q[0], d * q[1]], r))))?;
        }
        add(Piece::new(name, m, vec![Place::flat([*a, t, *z])]));
    }
    for (name, x, a, b) in &upright {
        let l = b - a;
        let at = along(l);
        // Zapfen vorn (x = 0) und hinten (x = d)
        let mut tn = tenons([0.0, l], [0.0, 0.0], &at, t);
        tn.extend(tenons([d, 0.0], [d, l], &at, t));
        let m = with_tenons(crate::flatkit::rect(0.0, 0.0, d, l), &tn, o.tool)?;
        add(Piece::new(name, m, vec![Place::side([*x, t, *a])]));
    }
    // --- Dach: das linke Brett liegt am First über der Kante des rechten
    let len = d + 2.0 * t + 2.0 * o.eave;
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let roof = |extra: f64| -> Result<Multi, String> {
        // x entlang des Hauses, y vom First (0) nach unten
        let mut m = vec![];
        for y in [o.eave + t / 2.0, o.eave + 1.5 * t + d] {
            m.extend(mortises([y, 0.0], true, &up, t, o.play, o.tool));
        }
        plate(crate::flatkit::rect(0.0, -extra, len, slope + o.eave), &m)
    };
    // rechts: die Unterseite liegt auf der Schräge, nach außen zeigt (1, 0, 1); links gespiegelt
    out.pieces.push(Piece::new("houseRoofA", roof(0.0)?, vec![Place { o: [mid, d + 2.0 * t + o.eave, h + mid], u: [0.0, -1.0, 0.0], v: [k, 0.0, -k] }]));
    out.pieces.push(Piece::new("houseRoofB", roof(t)?, vec![Place { o: [mid, -o.eave, h + mid], u: [0.0, 1.0, 0.0], v: [-k, 0.0, -k] }]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn opts() -> Opts {
        Opts { feeder: false, w: 240.0, d: 100.0, h: 220.0, t: 10.0, play: 0.2, eave: 25.0, cols: 2, rows: 2, rim: 30.0, hang: 8.0, drain: true, tool: 0.0 }
    }
    #[test]
    fn houses_fit_together() {
        for feeder in [false, true] {
            for (w, d, h, t, tool) in [(240.0, 100.0, 220.0, 10.0, 0.0), (320.0, 140.0, 300.0, 15.0, 6.0), (180.0, 80.0, 150.0, 6.0, 3.0), (400.0, 200.0, 260.0, 18.0, 8.0)] {
                for (cols, rows) in [(1, 1), (2, 2), (3, 2)] {
                    let o = Opts { feeder, w, d, h, t, tool, cols, rows, ..opts() };
                    let b = house(&o).unwrap();
                    let name = format!("{feeder} {w} {t} {cols}x{rows}");
                    if b.tight {
                        assert!(cols == 3, "{name}");
                        continue;
                    }
                    for p in &b.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > (0.4 * t).max(2.9), "{name} {} {th:?}", p.name);
                    }
                    assert_eq!(clash(&b.pieces, t, 0.03), None, "{name}");
                }
            }
        }
    }
    /// von Hand: 240 breit, Traufe 220, Dach 45 Grad: First bei 340, darauf die Bretter
    #[test]
    fn sizes_by_hand() {
        let b = house(&opts()).unwrap();
        assert!((b.high - (340.0 + 10.0 * std::f64::consts::SQRT_2)).abs() < 1e-9);
        let of = |n: &str| b.pieces.iter().find(|p| p.name == n).unwrap();
        // Brett: 100 + 2 · 10 + 2 · 25 = 170 lang; 240 / √2 = 169,71 + 25 breit, links 10 mehr
        let s = span(&of("houseRoofA").area);
        assert!((s[2] - 170.0).abs() < 1e-9 && (s[3] - s[1] - 194.706).abs() < 0.001, "{s:?}");
        let s = span(&of("houseRoofB").area);
        assert!((s[3] - s[1] - 204.706).abs() < 0.001);
        // 2 × 2 Fächer: ein Boden, zwei Zwischenböden, zwei Seiten, zwei Trenner
        assert_eq!((of("houseShelf").at.len(), of("houseSide").at.len(), of("houseDivider").at.len()), (2, 2, 2));
        // Fach: 240 − 2 · (12 + 10) − 10 = 186 / 2 = 93; hoch: 210 − 22 − 10 = 178 / 2 = 89
        assert!((b.cell[0] - 93.0).abs() < 1e-9 && (b.cell[1] - 89.0).abs() < 1e-9, "{:?}", b.cell);
    }
}
