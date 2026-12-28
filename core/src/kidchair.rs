//! KINDERSTUHL: zwei Seiten aus einem Stück (Beine und Lehne), dazwischen Sitz, zwei Leisten und die schräge Rückenlehne. Alles steckt mit
//! durchgehenden Zapfen und wird verleimt. Hinten reichen die Füße so weit wie die Lehne, damit er nicht so leicht kippt.
//! Wie viel er trägt, wird nicht berechnet. Lage: x nach rechts (Mitte 0), y nach hinten (vorn 0), z nach oben.
use crate::flatkit::{area_of, filleted, rect, round_rect, slot, soften, turned, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Breite außen, Tiefe des Sitzes, Höhe des Sitzes, Höhe der Lehne über dem Boden
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub back: f64,
    /// Neigung der Lehne in Grad
    pub lean: f64,
    pub rail: f64,
    /// Form (Ø 1) als Ausschnitt in der Lehne, leer = keine; Durchmesser
    pub motif: Vec<XY>,
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Chair {
    pub pieces: Vec<Piece>,
    /// Feld für die Schrift: Teil und Rechteck (Lehne, mit Motiv der Sitz)
    pub text: (usize, [f64; 4]),
    /// Größe des Motivs, 0 = passt nicht oder keins
    pub motif: f64,
    /// Tiefe unten
    #[cfg_attr(not(test), allow(dead_code))]
    pub deep: f64,
}

/// kleinste Maße: Breite, Tiefe, Höhe des Sitzes, Höhe der Lehne darüber
pub fn least(t: f64) -> [f64; 4] {
    [8.0 * t, 11.0 * t, 9.0 * t, 9.0 * t]
}

pub fn chair(o: &Opts) -> Result<Chair, String> {
    let (w, d, h, t, tool) = (o.w, o.d, o.h, o.t, o.tool);
    let l = least(t);
    if w < l[0] || d < l[1] || h < l[2] || o.back - h < l[3] {
        return Err("small".into());
    }
    let free = w - 2.0 * t;
    let (s, c) = o.lean.to_radians().sin_cos();
    let up = o.back - h;
    let dx = up * s / c;
    // Pfosten der Lehne, Rand über dem Sitz
    let post = (3.2 * t).max(45.0).min(0.35 * d);
    let cheek = (1.5 * t).max(12.0);
    let deep = d + dx;
    let long = up / c;
    let r = (0.4 * post).min(22.0);
    // --- Seite (u = y, v = z), hinten unten so weit wie oben. Vorderkante des Pfostens: um `post` nach vorn versetzt
    let front = |z: f64| d + (z - h) * s / c - post / c;
    let ring = filleted(&[
        ([0.0, 0.0], 3.0),
        ([deep, 0.0], 3.0),
        ([d, h], (1.5 * post).min(0.3 * h)),
        ([deep, o.back], r),
        ([front(o.back), o.back], r),
        ([front(h + cheek), h + cheek], (0.6 * post).min(0.25 * up)),
        ([0.0, h + cheek], r.min(0.8 * cheek)),
    ]);
    let rail = o.rail.min(0.3 * h).max(3.0 * t.min(12.0));
    let leg = (0.17 * deep).max(2.0 * t);
    // Bogen zwischen den Füßen, darüber bleiben Leiste und etwas Holz
    let arc = (h - t - rail - 1.5 * t).min(0.5 * h).min(deep / 2.0 - leg);
    let mut cuts: Vec<Multi> = vec![];
    if arc > 8.0 {
        cuts.push(area_of(round_rect(leg, -arc, deep - leg, arc, (0.98 * arc).min((deep - 2.0 * leg) / 2.0 - 0.01))));
    }
    let across = tabs(d, 130.0, t);
    cuts.extend(mortises([0.0, h - t / 2.0], false, &across, t, o.play, tool));
    let tr = tabs(rail, rail, t.min(rail / 6.0));
    let rails = [1.7 * t, d - 1.7 * t];
    for y in rails {
        cuts.extend(mortises([y, h - t - rail], true, &tr, t, o.play, tool));
    }
    // Lehne: in der Mitte des Pfostens, `s0` ab der Sitzhöhe schräg hinauf
    let high = (0.52 * long).min(190.0).max(5.0 * t);
    let s0 = long - (1.3 * t).max(12.0) - high;
    let mid = |q: f64| -> XY { [d - c * post / 2.0 + s * q, h + s * post / 2.0 + c * q] };
    let tb = tabs(high, 110.0, t);
    for q in &tb {
        let l = (q[1] - q[0] + o.play) / 2.0;
        let e = (t + o.play) / 2.0;
        cuts.push(area_of(turned(slot(-l, -e, l, e, tool, [true; 4]), c.atan2(s), mid(s0 + (q[0] + q[1]) / 2.0))));
    }
    let side = plate(area_of(ring), &cuts)?;
    let x = [-w / 2.0, w / 2.0 - t];
    let mut out = Chair { deep, ..Default::default() };
    out.pieces.push(Piece::new("chairSide", side, x.iter().map(|x| Place::side([*x, 0.0, 0.0])).collect()));
    // --- Bretter zwischen den Seiten, u = x
    let ends = |len: f64, at: &[XY]| -> Vec<Multi> {
        let mut q = tenons([free, 0.0], [free, len], at, t);
        q.extend(tenons([0.0, len], [0.0, 0.0], &at.iter().rev().map(|q| [len - q[1], len - q[0]]).collect::<Vec<_>>(), t));
        q
    };
    let x0 = t - w / 2.0;
    out.pieces.push(Piece::new("stoolSeat", with_tenons(rect(0.0, 0.0, free, d), &ends(d, &across), tool)?, vec![Place::flat([x0, 0.0, h - t])]));
    out.pieces.push(Piece::new("stoolRail", with_tenons(rect(0.0, 0.0, free, rail), &ends(rail, &tr), tool)?, rails.iter().map(|y| Place::front([x0, y + t / 2.0, h - t - rail])).collect()));
    // Lehne: oben ein flacher Bogen
    let bow = (0.12 * high).min(0.8 * t);
    let mut ring: Vec<XY> = vec![[0.0, 0.0], [free, 0.0]];
    ring.extend((0..=40).map(|i| 1.0 - i as f64 / 20.0).map(|x| [free * (1.0 + x) / 2.0, high + bow * (1.0 - x * x)]));
    let mut rest = with_tenons(area_of(ring), &ends(high, &tb), tool)?;
    let m = o.size.min(high - 2.2 * t.max(10.0)).min(0.6 * free);
    if o.motif.len() > 2 && m >= (2.0 * tool).max(15.0) {
        let q: Vec<XY> = o.motif.iter().map(|q| [free / 2.0 + q[0] * m, high / 2.0 + q[1] * m]).collect();
        rest = plate(rest, &[area_of(if tool > 0.0 { soften(&q, tool / 2.0, 0.0) } else { q })])?;
        out.motif = m;
    }
    out.text = if out.motif > 0.0 { (1, [0.15 * free, 0.25 * d, 0.85 * free, 0.6 * d]) } else { (3, [0.08 * free, 0.2 * high, 0.92 * free, 0.82 * high]) };
    let q = mid(s0);
    out.pieces.push(Piece::new("chairBack", rest, vec![Place { o: [x0, q[0] + c * t / 2.0, q[1] - s * t / 2.0], u: [1.0, 0.0, 0.0], v: [0.0, s, c] }]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, span, thinnest};
    use crate::kit::clash;

    pub fn defaults() -> Opts {
        Opts { w: 320.0, d: 270.0, h: 260.0, back: 520.0, lean: 8.0, rail: 60.0, motif: circle([0.0, 0.0], 0.5), size: 60.0, t: 18.0, play: 0.2, tool: 0.0 }
    }
    #[test]
    fn every_chair_fits_together() {
        for (w, d, h, back, t, tool, lean) in [(320.0, 270.0, 260.0, 520.0, 18.0, 6.0, 8.0), (320.0, 270.0, 260.0, 520.0, 18.0, 0.0, 0.0), (420.0, 400.0, 450.0, 880.0, 27.0, 8.0, 10.0), (100.0, 80.0, 70.0, 140.0, 4.0, 0.0, 12.0), (150.0, 200.0, 170.0, 340.0, 18.0, 6.0, 15.0)] {
            let o = Opts { w, d, h, back, t, tool, lean, ..defaults() };
            let name = format!("{w} {d} {h} {t}");
            let m = chair(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            assert_eq!(m.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 6);
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.6 * t, "{name} {}: {th:?}", p.name);
            }
            let b = span(&m.pieces[0].area);
            assert!(b[1].abs() < 1e-6 && (b[3] - back).abs() < 1e-6, "{name} {b:?}");
            // die Füße reichen so weit nach hinten wie die Lehne
            assert!((b[2] - m.deep).abs() < 1.0, "{name} {b:?} {}", m.deep);
        }
    }
    /// von Hand: 8° Neigung auf 260 mm Lehne sind 260 · tan 8° = 36,54 mm
    #[test]
    fn sizes_by_hand() {
        let m = chair(&defaults()).unwrap();
        assert!((m.deep - 306.54).abs() < 0.01, "{}", m.deep);
        assert_eq!(m.motif, 60.0);
        assert_eq!(m.text.0, 1);
        assert_eq!(chair(&Opts { motif: vec![], ..defaults() }).unwrap().text.0, 3);
        assert!(chair(&Opts { w: 100.0, ..defaults() }).is_err());
    }
}
