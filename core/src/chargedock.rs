//! LADESTATION: Geräte stehen hochkant zwischen Trennwänden auf einem Zwischenboden, darunter ist Platz für das Netzteil. Hinten ist alles
//! offen: Dort kommen die Kabel durch Kerben im Zwischenboden, und die Wärme kann weg. Lage: x nach rechts, y nach hinten, z nach oben.
use crate::flatkit::{area_of, filleted, rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::motifs::{put, widest};

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub n: usize,
    /// Platz je Gerät, ganze Tiefe, Platz unter dem Zwischenboden, Höhe der Trennwände darüber
    pub gap: f64,
    pub deep: f64,
    pub foot: f64,
    pub high: f64,
    /// Breite der Kerben für die Stecker
    pub cable: f64,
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
    /// so breit sind die Kerben wirklich
    pub cable: f64,
    pub motif: f64,
}

/// kleinster Platz je Gerät, kleinste Tiefe, Fußhöhe und Höhe der Trennwände
pub fn least(o: &Opts) -> [f64; 4] {
    let t = o.t;
    [(1.5 * o.cable).max(o.cable + 1.25 * t), 16.0 * t + 10.0, 5.0 * t, 5.0 * t]
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, tool, n) = (o.t, o.tool, o.n.clamp(1, 12));
    let l = least(o);
    if o.gap < l[0] - 1e-9 || o.deep < l[1] - 1e-9 || o.foot < l[2] - 1e-9 || o.high < l[3] - 1e-9 {
        return Err("small".into());
    }
    let e = (1.2 * t).max(4.0);
    let w = n as f64 * o.gap + (n - 1) as f64 * t;
    // die Wand vorn steht ein Stück über den Zwischenboden, damit nichts nach vorn rutscht
    let lip = (2.0 * t).max(8.0);
    let (z, y0, y1) = (o.foot, e + t, o.deep - e);
    let ly = y1 - y0;
    // Kerben von hinten, davor stecken die Trennwände
    let deep = 0.36 * ly;
    let wall = ly - deep - 1.5 * t;
    let tall = z + t + o.high;
    let mut out = Made { size: [w + 2.0 * t, o.deep, tall], cable: o.cable, ..Default::default() };

    let across = tabs(ly, 90.0, t);
    let along = tabs(w, 110.0, t);
    let flip = |at: &[XY], l: f64| -> Vec<XY> { at.iter().rev().map(|q| [l - q[1], l - q[0]]).collect() };
    // --- vorn, von z = 0 bis über den Zwischenboden
    let h = z + t + lip;
    let up = tabs(h, 90.0, t);
    let mut q = tenons([w, 0.0], [w, h], &up, t);
    q.extend(tenons([0.0, h], [0.0, 0.0], &flip(&up, h), t));
    let front = plate(with_tenons(rect(0.0, 0.0, w, h), &q, tool)?, &mortises([0.0, z + t / 2.0], false, &along, t, o.play, tool))?;
    out.text = (0, [1.5 * t, 0.15 * z, w - 1.5 * t, 0.85 * z]);
    out.pieces.push(Piece::new("dockFront", front, vec![Place::front([t, e + t, 0.0])]));
    // --- Leiste hinten, liegt auf dem Tisch und hält Netzteil und Seiten
    let low = (0.35 * z).max(3.0 * t);
    let mid = tabs(low, 90.0, t);
    let mut q = tenons([w, 0.0], [w, low], &mid, t);
    q.extend(tenons([0.0, low], [0.0, 0.0], &flip(&mid, low), t));
    out.pieces.push(Piece::new("dockRail", with_tenons(rect(0.0, 0.0, w, low), &q, tool)?, vec![Place::front([t, y1, 0.0])]));
    // --- Zwischenboden
    let x = |i: usize| i as f64 * (o.gap + t);
    let c = o.cable / 2.0;
    let feet = tabs(wall, 90.0, t);
    let mut holes: Vec<_> = (0..n).map(|i| x(i) + o.gap / 2.0).map(|m| area_of(filleted(&[([m - c, ly - deep], 0.9 * c), ([m + c, ly - deep], 0.9 * c), ([m + c, ly + 5.0], 0.0), ([m - c, ly + 5.0], 0.0)]))).collect();
    for i in 1..n {
        holes.extend(mortises([x(i) - t / 2.0, t], true, &feet, t, o.play, tool));
    }
    let mut q = tenons([0.0, 0.0], [w, 0.0], &along, t);
    q.extend(tenons([w, 0.0], [w, ly], &across, t));
    q.extend(tenons([0.0, ly], [0.0, 0.0], &flip(&across, ly), t));
    out.pieces.push(Piece::new("dockDeck", plate(with_tenons(rect(0.0, 0.0, w, ly), &q, tool)?, &holes)?, vec![Place::flat([t, y0, z])]));
    // --- Trennwände: oben vorn abgerundet; sie beginnen ein Stück hinter der Wand vorn
    let r = (0.45 * o.high).min(0.45 * wall);
    let fin = |a: f64, b: f64, h: f64| filleted(&[([a, 0.0], 0.0), ([b, 0.0], 0.0), ([b, h], (0.3 * r).max(2.0)), ([a, h], r)]);
    if n > 1 {
        let area = with_tenons(area_of(fin(0.0, wall, o.high)), &tenons([0.0, 0.0], [wall, 0.0], &feet, t), tool)?;
        out.pieces.push(Piece::new("dockFin", area, (1..n).map(|i| Place::side([t + x(i) - t, y0 + t, z + t])).collect()));
    }
    // --- Seiten
    let mut cuts = mortises([y0, z + t / 2.0], false, &across, t, o.play, tool);
    cuts.extend(mortises([e + t / 2.0, 0.0], true, &up, t, o.play, tool));
    cuts.extend(mortises([y1 - t / 2.0, 0.0], true, &mid, t, o.play, tool));
    let ring = filleted(&[([0.0, 0.0], 3.0), ([o.deep, 0.0], 3.0), ([o.deep, z + t + 2.0 * t], (0.5 * r).min(1.5 * t)), ([y0 + t + wall, tall], (0.3 * r).max(2.0)), ([0.0, tall], r)]);
    if o.motif.len() > 2 {
        // im Feld unter dem Zwischenboden, zwischen Wand vorn und Leiste hinten: dort kommt auch Luft hinein
        let f = [[y0, 0.0], [y1 - t, 0.0], [y1 - t, z], [y0, z]];
        let (c, r) = widest(&f);
        let s = o.size.min(2.0 * (r - (1.2 * t).max(4.0)));
        if s >= (2.0 * tool).max(8.0) {
            out.motif = s;
            let m = put(&o.motif, c, s, 0.0);
            cuts.push(area_of(if tool > 0.0 { soften(&m, tool / 2.0, 0.0) } else { m }));
        }
    }
    out.pieces.push(Piece::new("dockSide", plate(area_of(ring), &cuts)?, vec![Place::side([0.0; 3]), Place::side([w + t, 0.0, 0.0])]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { n: 4, gap: 18.0, deep: 120.0, foot: 45.0, high: 80.0, cable: 11.0, motif: circle([0.0, 0.0], 0.5), size: 24.0, t: 4.0, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_dock_fits_together() {
        for (n, gap, deep, foot, high, t, tool) in [(4, 18.0, 120.0, 45.0, 80.0, 4.0, 0.0), (1, 40.0, 140.0, 60.0, 60.0, 6.0, 3.0), (12, 17.0, 100.0, 30.0, 40.0, 3.0, 2.0), (6, 24.0, 200.0, 70.0, 140.0, 6.0, 3.0), (3, 36.0, 300.0, 90.0, 90.0, 18.0, 6.0)] {
            let o = Opts { n, gap, deep, foot, high, t, tool, ..defaults() };
            let name = format!("{n} {gap} {deep} {t}");
            let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e} {:?}", least(&o)));
            assert_eq!(clash(&m.pieces, t, 0.05), None, "{name}");
            // vorn, Leiste, Zwischenboden, zwei Seiten und n − 1 Trennwände
            assert_eq!(m.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 5 + n - 1);
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 0.5 * t, "{name} {}: {th:?}", p.name);
            }
        }
    }
    /// von Hand: vier Plätze je 18 und drei Trennwände je 4 → 84, dazu zwei Seiten → 92; 45 + 4 + 80 = 129 hoch
    #[test]
    fn sizes_by_hand() {
        let m = build(&defaults()).unwrap();
        assert_eq!(m.size, [92.0, 120.0, 129.0]);
        assert_eq!(m.motif, 24.0);
        assert!(build(&Opts { gap: 12.0, ..defaults() }).is_err());
        assert!(build(&Opts { foot: 15.0, ..defaults() }).is_err());
    }
}
