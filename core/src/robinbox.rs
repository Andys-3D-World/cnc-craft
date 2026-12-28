//! HALBHÖHLE: Nistkasten mit halboffener Vorderseite für Rotkehlchen, Hausrotschwanz und Bachstelze. Maße nach den Bauanleitungen von NABU
//! (2023) und LBV: innen etwa 12 × 12 cm, Vorderwand 8 bis 11 cm, darüber rund 7 cm offen, schräges Dach mit Überstand nach vorn.
//! Der Aufbau mit Zapfen ist eigen. Lage: Breite = x, Tiefe = y (vorn 0), Höhe = z; gehört zu gardenhouse.rs.
use crate::flatkit::{area_of, circle, rect, round_rect};
use crate::gardenhouse::{House, Opts};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

/// Rechteck mit leicht gerundeten Ecken
fn round(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    area_of(round_rect(x0, y0, x1, y1, 4.0))
}
/// `w` × `d` innen, `h` = Höhe hinten, `gate` = freie Höhe über der Vorderwand
pub fn robin(o: &Opts) -> Result<House, String> {
    let (w, d, h, t, tool) = (o.w, o.d, o.h, o.t, o.tool);
    let e = (1.2 * t).max(4.0);
    // die Rückwand steht hinter den Seiten und links und rechts etwas über
    let (b, wide) = (e + t + d, w + 2.0 * (t + e));
    // das Dach fällt nach vorn um 12 Grad
    let (sn, c) = 12f64.to_radians().sin_cos();
    let s = sn / c;
    let roof = |y: f64| h - s * (b - y);
    let front = roof(e) - o.gate;
    if w < 6.0 * t || d < 6.0 * t || front < e + 3.0 * t || o.gate < 20.0 {
        return Err("small".into());
    }
    let (up, fr, dp) = (tabs(h, 130.0, t), tabs(front, 130.0, t), tabs(d, 130.0, t));
    let bw = tabs(w, 130.0, t);
    let flip = |at: &[[f64; 2]], l: f64| -> Vec<[f64; 2]> { at.iter().rev().map(|q| [l - q[1], l - q[0]]).collect() };
    // Seite: x nach hinten, y nach oben
    let side = {
        let body = with_tenons(area_of(vec![[0.0, 0.0], [b, 0.0], [b, h], [0.0, roof(0.0)]]), &tenons([b, 0.0], [b, h], &up, t), tool)?;
        let mut cuts = mortises([e + t / 2.0, 0.0], true, &fr, t, o.play, tool);
        cuts.extend(mortises([e + t, e + t / 2.0], false, &dp, t, o.play, tool));
        plate(body, &cuts)?
    };
    let x = [e, wide - e - t];
    let mut cuts: Vec<Multi> = x.iter().flat_map(|x| mortises([x + t / 2.0, 0.0], true, &up, t, o.play, tool)).collect();
    cuts.extend(mortises([e + t, e + t / 2.0], false, &bw, t, o.play, tool));
    if o.hang > 0.0 {
        cuts.push(area_of(circle([wide / 2.0, h - (0.12 * h).max(o.hang + 8.0)], (o.hang / 2.0).max(tool / 2.0))));
    }
    let mut ft = tenons([w, 0.0], [w, front], &fr, t);
    ft.extend(tenons([0.0, front], [0.0, 0.0], &flip(&fr, front), t));
    let mut bt = tenons([w, 0.0], [w, d], &dp, t);
    bt.extend(tenons([w, d], [0.0, d], &flip(&bw, w), t));
    bt.extend(tenons([0.0, d], [0.0, 0.0], &flip(&dp, d), t));
    let r = 2.5_f64.max(tool / 2.0);
    let drain: Vec<Multi> = if o.drain { [[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]].iter().map(|q| area_of(circle([q[0] * w, q[1] * d], r))).collect() } else { vec![] };
    let deep = (o.eave + b + t) / c;
    let pieces = vec![
        Piece::new("houseFront", with_tenons(rect(0.0, 0.0, w, front), &ft, tool)?, vec![Place::front([e + t, e + t, 0.0])]),
        Piece::new("houseBack", plate(round(0.0, 0.0, wide, h), &cuts)?, vec![Place::front([0.0, b + t, 0.0])]),
        Piece::new("houseSide", side, x.iter().map(|x| Place::side([*x, 0.0, 0.0])).collect()),
        Piece::new("houseFloor", plate(with_tenons(rect(0.0, 0.0, w, d), &bt, tool)?, &drain)?, vec![Place::flat([e + t, e + t, e])]),
        Piece::new("houseLid", round(0.0, 0.0, wide + 2.0 * o.eave.min(20.0), deep), vec![Place { o: [-o.eave.min(20.0), -o.eave, roof(-o.eave)], u: [1.0, 0.0, 0.0], v: [0.0, c, sn] }]),
    ];
    let low = e + t;
    Ok(House { pieces, high: h + s * t + t / c, cell: [w, d], tight: false, text: Some((0, [2.0 * t, low + 0.15 * (front - low), w - 2.0 * t, front - 0.2 * (front - low)])) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { kind: "robin".into(), w: 120.0, d: 120.0, h: 200.0, t: 18.0, play: 0.2, eave: 40.0, cols: 1, rows: 1, rim: 0.0, hang: 8.0, drain: true, gate: 70.0, tool: 0.0 }
    }
    #[test]
    fn every_box_fits_together() {
        for (w, d, h, t, gate, tool) in [(120.0, 120.0, 200.0, 18.0, 70.0, 6.0), (120.0, 120.0, 200.0, 18.0, 70.0, 0.0), (140.0, 130.0, 190.0, 10.0, 70.0, 3.0), (110.0, 110.0, 230.0, 6.0, 90.0, 0.0), (200.0, 180.0, 260.0, 15.0, 100.0, 4.0)] {
            let o = Opts { w, d, h, t, gate, tool, ..defaults() };
            let name = format!("{w} {d} {h} {t}");
            let m = robin(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            assert_eq!(m.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 6);
            // ohne die runden Löcher: die sind selbst schmal
            let m = robin(&Opts { hang: 0.0, drain: false, ..o.clone() }).unwrap();
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.55 * t, "{name} {}: {th:?}", p.name);
            }
        }
    }
    /// von Hand: Vorderwand ab y = 21,6, Rückwand ab 159,6 → 138 mal tan 12° = 29,33 tiefer als hinten; 200 − 29,33 − 70 = 100,67
    #[test]
    fn sizes_by_hand() {
        let m = robin(&defaults()).unwrap();
        let top = crate::flatkit::span(&m.pieces[0].area)[3];
        assert!((top - 100.667).abs() < 0.01, "{top}");
        assert!(robin(&Opts { gate: 120.0, ..defaults() }).is_err());
    }
}
