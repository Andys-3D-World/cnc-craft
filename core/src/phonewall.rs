//! WANDTASCHE FÜR HANDY ODER FERNBEDIENUNG: Rückwand zum Anschrauben, davor eine Tasche aus Vorderwand, Boden und zwei Seiten. Im Boden
//! ist ein Loch, durch das der Stecker von unten kommt. Welt: x nach rechts, y nach hinten (Rückwand hinten), z nach oben.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// innen: Breite und Tiefe der Tasche, Anzahl der Fächer nebeneinander
    pub w: f64,
    pub d: f64,
    pub n: usize,
    /// Höhe der Vorderwand und wie weit die Rückwand darüber steht
    pub pocket: f64,
    pub over: f64,
    /// Breite des Lochs im Boden, 0 = ohne
    pub cable: f64,
    pub screw: f64,
    pub radius: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    /// Feld für den Namen auf der Vorderwand
    pub text: Vec<[f64; 4]>,
    pub size: V3,
    /// das Loch für das Kabel passt in den Boden
    pub cable_ok: bool,
}
/// Rand der Platten neben und unter den Schlitzen
fn edge(t: f64) -> f64 {
    (1.1 * t).max(4.5)
}
pub fn build(o: &Opts) -> Result<Made, String> {
    let (t, e, n) = (o.t, edge(o.t), o.n.max(1));
    let wi = n as f64 * o.w + (n - 1) as f64 * t;
    let (wide, front, back) = (wi + 2.0 * (t + e), o.pocket, o.pocket + o.over);
    if !(t > 0.0) || o.w < 20.0 || o.d < 8.0 || front < e + t + 20.0 || o.over < 0.0 {
        return Err("small".into());
    }
    // --- Zapfen: der Boden greift vorn und hinten in die Platten, die Seiten stehen auf ihm
    let kf = tabs(wi, 70.0, t);
    let ks = tabs(front - e - t, 60.0, t);
    let mut floor = with_tenons(rect(0.0, 0.0, wi, o.d), &tenons([0.0, 0.0], [wi, 0.0], &kf, t).into_iter().chain(tenons([wi, o.d], [0.0, o.d], &kf, t)).collect::<Vec<_>>(), o.tool)?;
    let hole = (o.d - 2.0 * (0.8 * t).max(3.0)).min(16.0);
    let cable_ok = o.cable <= 0.0 || (hole >= 8.0_f64.max(o.tool) && o.cable + 2.0 * (1.5 * t).max(6.0) <= o.w);
    if o.cable > 0.0 && cable_ok {
        let w = o.cable.max(hole);
        floor = cut(floor, &(0..n).map(|i| i as f64 * (o.w + t) + o.w / 2.0).map(|x| area_of(round_rect(x - w / 2.0, (o.d - hole) / 2.0, x + w / 2.0, (o.d + hole) / 2.0, hole / 2.0))).collect::<Vec<_>>())?;
    }
    let deep = o.d;
    let hs = front - e - t;
    let side = with_tenons(rect(0.0, 0.0, deep, hs), &tenons([deep, 0.0], [deep, hs], &ks, t).into_iter().chain(tenons([0.0, hs], [0.0, 0.0], &ks, t)).collect::<Vec<_>>(), o.tool)?;
    // --- Schlitze in beiden Platten: unten der Boden, darüber links, rechts und zwischen den Fächern die Seiten
    let xs: Vec<f64> = (0..=n).map(|i| e + i as f64 * (o.w + t)).collect();
    let mut slots: Vec<Multi> = mortises([e + t, e + t / 2.0], false, &kf, t, o.play, o.tool);
    slots.extend(xs.iter().flat_map(|x| mortises([x + t / 2.0, e + t], true, &ks, t, o.play, o.tool)));
    let r = o.radius.min(0.1 * wide);
    // vorn oben in der Mitte jedes Fachs eine Mulde für den Finger, wenn darunter noch genug Holz bleibt
    let dip = (0.2 * o.w).clamp(8.0, 16.0);
    // über die Zapfenlöcher der Trennwände darf keine Schrift laufen
    let text = (0..n).map(|i| e + t + i as f64 * (o.w + t)).map(|x| [x + 3.0, e + t + 4.0, x + o.w - 3.0, front - dip - 5.0]).collect();
    let mut top = plate(area_of(soft(wide, front, r)), &slots)?;
    let dips: Vec<Multi> = (0..n).map(|i| area_of(circle([e + t + i as f64 * (o.w + t) + o.w / 2.0, front + 0.35 * dip], 1.05 * dip))).collect();
    top = cut(top, &dips)?;
    if o.screw > 0.0 {
        // zwei Schrauben oben; hinter dem Gerät stören flache Köpfe nicht
        let y = back - (o.screw + 8.0).max(o.screw + 2.0 * t);
        let q = if y > front + o.screw { y } else { front - 0.35 * hs };
        let x = (0.22 * wide).max(e + t + o.screw + 4.0);
        slots.extend([x, wide - x].map(|x| area_of(circle([x, q], o.screw / 2.0))));
    }
    let rear = plate(area_of(soft(wide, back, r)), &slots)?;
    let floor_at = [e + t, t, e];
    Ok(Made {
        pieces: vec![
            Piece::new("phwBack", rear, vec![Place::front([0.0, t + deep + t, 0.0])]),
            Piece::new("phwFront", top, vec![Place::front([0.0, t, 0.0])]),
            Piece::new("phwFloor", floor, vec![Place::flat(floor_at)]),
            Piece::new("phwSide", side, xs.iter().map(|x| Place::side([*x, t, e + t])).collect()),
        ],
        text,
        size: [wide, deep + 2.0 * t, back],
        cable_ok,
    })
}
/// Platte mit runden Ecken
fn soft(w: f64, h: f64, r: f64) -> Vec<XY> {
    if r < 0.2 { round_rect(0.0, 0.0, w, h, 0.0) } else { soften(&[[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]], r, 0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { w: 82.0, d: 15.0, n: 1, pocket: 80.0, over: 60.0, cable: 16.0, screw: 4.5, radius: 10.0, t: 4.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_pocket_goes_together() {
        for (n, w, d, t, tool, pocket, cable) in [(1, 82.0, 15.0, 4.0, 0.0, 80.0, 16.0), (2, 82.0, 17.0, 5.0, 3.0, 80.0, 16.0), (4, 60.0, 30.0, 3.0, 2.0, 60.0, 0.0), (1, 175.0, 22.0, 6.0, 3.0, 130.0, 30.0), (3, 50.0, 40.0, 4.0, 0.0, 110.0, 20.0)] {
            let m = build(&Opts { n, w, d, t, tool, pocket, cable, ..defaults() }).unwrap();
            assert_eq!(clash(&m.pieces, t, 0.02), None, "{n} {w} {t}");
            assert!(m.cable_ok);
            // Boden und Seiten greifen vorn und hinten gleich weit in die Platten
            for (p, i) in [(&m.pieces[2], 1), (&m.pieces[3], 0)] {
                let b = crate::flatkit::span(&p.area);
                assert!((b[i] + t).abs() < 1e-6 && (b[i + 2] - d - t).abs() < 1e-6, "{}: {b:?}", p.name);
            }
            assert_eq!(m.pieces[3].at.len(), n + 1);
            for p in &m.pieces {
                assert_eq!(p.area.len(), 1, "{}", p.name);
                let th = thinnest(&p.area).map_or(9.0, |t| t.0);
                assert!(th > 2.4, "{} {n} {t}: {th}", p.name);
            }
        }
    }
    #[test]
    fn sizes_by_hand() {
        // innen 82 breit, zwei Seiten zu 4 und außen je 4,5 Rand
        let m = build(&defaults()).unwrap();
        assert!((m.size[0] - 99.0).abs() < 1e-9 && (m.size[1] - 23.0).abs() < 1e-9 && (m.size[2] - 140.0).abs() < 1e-9);
        // flache Tasche: für ein Loch im Boden ist kein Platz mehr
        assert!(!build(&Opts { d: 10.0, t: 6.0, ..defaults() }).unwrap().cable_ok);
        assert!(build(&Opts { pocket: 20.0, ..defaults() }).is_err());
    }
}
