//! TISCH-ORDNER: zwei Seiten mit schräger Oberkante, dazwischen Wände, die nach hinten höher werden, und ein Boden. Vorn passen Karten und
//! Klammern hinein, hinten Stifte und Hefte. Lage: x nach rechts, y nach hinten, z nach oben, vorn links unten = 0.
use crate::flatkit::{area_of, filleted, rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::motifs::{put, widest};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Breite innen, Fächer hintereinander, Tiefe je Fach
    pub w: f64,
    pub n: usize,
    pub deep: f64,
    /// Höhe vorn und hinten
    pub low: f64,
    pub high: f64,
    /// Form (Ø 1) in den Seiten, leer = ohne; Durchmesser
    pub motif: Vec<XY>,
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub size: V3,
    /// Feld für den Text auf der Wand vorn: Teil und Rechteck
    pub text: (usize, [f64; 4]),
    pub motif: f64,
}

/// kleinste Breite innen, Tiefe je Fach und Höhe vorn
pub fn least(t: f64) -> [f64; 3] {
    [6.0 * t, 2.0 * t, 8.0 * t]
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, w, tool, n) = (o.t, o.w, o.tool, o.n.clamp(1, 8));
    let e = (1.2 * t).max(4.0);
    let (low, high) = (o.low, o.high.max(o.low));
    let l = least(t);
    if w < l[0] - 1e-9 || o.deep < l[1] - 1e-9 || low < l[2] - 1e-9 {
        return Err("small".into());
    }
    let y = |i: usize| e + i as f64 * (o.deep + t);
    let long = y(n) + t + e;
    // Oberkante der Seite an der Stelle `y`; die Wände enden dort, wo sie an ihrer Vorderseite ist
    let line = |y: f64| low + (high - low) * y / long;
    let r = (0.25 * low).min(18.0);
    let ring = filleted(&[([0.0, 0.0], 3.0), ([long, 0.0], 3.0), ([long, high], r.min(e)), ([0.0, low], r.min(e))]);
    let (y0, ly) = (y(0) + t, y(n) - y(0) - t);
    let across = tabs(ly, 90.0, t);
    let along = tabs(w, 110.0, t);
    let mut cuts = mortises([y0, e + t / 2.0], false, &across, t, o.play, tool);
    let flip = |at: &[XY], l: f64| -> Vec<XY> { at.iter().rev().map(|q| [l - q[1], l - q[0]]).collect() };
    let mut out = Made { size: [w + 2.0 * t, long, high], ..Default::default() };
    for i in 0..=n {
        // vorn und hinten bis zum Tisch, die mittleren stehen auf dem Boden
        let outer = i == 0 || i == n;
        let z = if outer { 0.0 } else { e + t };
        let h = line(y(i)) - z - 0.5;
        let up = tabs(h, 90.0, t);
        cuts.extend(mortises([y(i) + t / 2.0, z], true, &up, t, o.play, tool));
        let mut q = tenons([w, 0.0], [w, h], &up, t);
        q.extend(tenons([0.0, h], [0.0, 0.0], &flip(&up, h), t));
        let mut area = with_tenons(rect(0.0, 0.0, w, h), &q, tool)?;
        if outer {
            area = plate(area, &mortises([0.0, e + t / 2.0], false, &along, t, o.play, tool))?;
        }
        if i == 0 {
            let b = e + t;
            out.text = (out.pieces.len(), [2.0 * t, b + 0.1 * (h - b), w - 2.0 * t, h - 0.12 * (h - b)]);
        }
        out.pieces.push(Piece::new(if i == 0 { "pdkFront" } else { "pdkWall" }, area, vec![Place::front([t, y(i) + t, z])]));
    }
    let mut q = tenons([0.0, 0.0], [w, 0.0], &along, t);
    q.extend(tenons([w, 0.0], [w, ly], &across, t));
    q.extend(tenons([w, ly], [0.0, ly], &flip(&along, w), t));
    q.extend(tenons([0.0, ly], [0.0, 0.0], &flip(&across, ly), t));
    out.pieces.push(Piece::new("penBottom", with_tenons(rect(0.0, 0.0, w, ly), &q, tool)?, vec![Place::flat([t, y0, e])]));
    if o.motif.len() > 2 {
        // zwischen zwei Wänden, möglichst groß: im hintersten Fach, dort ist die Seite am höchsten
        let (a, b, z0) = (y(n - 1) + t, y(n), e + t);
        let f = [[a, z0], [b, z0], [b, line(b)], [a, line(a)]];
        let (c, r) = widest(&f);
        let s = o.size.min(2.0 * (r - (0.8 * t).max(3.0)));
        if s >= (2.0 * tool).max(10.0) {
            out.motif = s;
            let m = put(&o.motif, c, s, 0.0);
            cuts.push(area_of(if tool > 0.0 { soften(&m, tool / 2.0, 0.0) } else { m }));
        }
    }
    let side = plate(area_of(ring), &cuts)?;
    out.pieces.push(Piece::new("penSide", side, vec![Place::side([0.0, 0.0, 0.0]), Place::side([w + t, 0.0, 0.0])]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 180.0, n: 3, deep: 45.0, low: 55.0, high: 130.0, motif: circle([0.0, 0.0], 0.5), size: 30.0, t: 4.0, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_desk_box_fits_together() {
        for (w, n, deep, low, high, t, tool) in [(180.0, 3, 45.0, 55.0, 130.0, 4.0, 0.0), (240.0, 4, 50.0, 60.0, 160.0, 6.0, 3.0), (100.0, 1, 60.0, 80.0, 80.0, 4.0, 2.0), (300.0, 8, 25.0, 40.0, 220.0, 3.0, 0.0), (200.0, 2, 80.0, 150.0, 150.0, 18.0, 6.0)] {
            let o = Opts { w, n, deep, low, high, t, tool, ..defaults() };
            let name = format!("{w} {n} {deep} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            // Wände n + 1, Boden, zwei Seiten
            assert_eq!(m.pieces.iter().map(|p| p.at.len()).sum::<usize>(), n + 4);
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.6 * t, "{name} {}: {th:?}", p.name);
            }
        }
    }
    /// von Hand: Rand 4,8; vier Wände je 4 und drei Fächer je 45 → 4,8 + 16 + 135 + 4,8 = 160,6
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert!((m.size[1] - 160.6).abs() < 1e-9, "{:?}", m.size);
        assert_eq!(m.motif, 30.0);
        assert!(build(&Opts { low: 20.0, ..defaults() }).is_err());
    }
}
