//! HOCKER, TRITT UND BANK: zwei Seitenteile, Sitz oder Stufen und Leisten dazwischen. Alles steckt mit durchgehenden Zapfen und wird
//! verleimt. Wie viel es trägt, hängt von Holz, Faser und Leim ab und wird nicht berechnet.
//!
//! Lage: x nach rechts, y nach hinten, z nach oben; Mitte bei x = y = 0, der Boden ist z = 0. Der Tritt hat seine Stufe vorn.
use crate::flatkit::{area_of, cut, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["stool", "step", "bench"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// zwei Stufen
    pub step: bool,
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    pub radius: f64,
    /// so weit steht der Sitz über die Seitenteile hinaus
    pub inset: f64,
    pub rail: f64,
    /// Griffloch im Sitz oder in der oberen Stufe
    pub grip: bool,
    /// Form (Ø 1) in den Seitenteilen, 0 Punkte = ohne; Durchmesser
    pub motif: Vec<XY>,
    pub size: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stool {
    pub pieces: Vec<Piece>,
    /// freie Länge zwischen den Seitenteilen
    pub span: f64,
    /// Feld für die Schrift auf dem Sitz (unterste Stufe beim Tritt): Teil und Rechteck
    pub text: (usize, [f64; 4]),
    /// Größe des Motivs, 0 = passt nicht oder keins
    pub motif: f64,
}

pub fn stool(o: &Opts) -> Result<Stool, String> {
    let (w, d, h, t, tool) = (o.w, o.d, o.h, o.t, o.tool);
    let hi = h - t;
    let inset = o.inset.clamp(0.0, w * 0.3);
    // Außenseiten der Seitenteile bei ±xs, dazwischen die Leisten
    let xs = w / 2.0 - inset;
    let free = 2.0 * (xs - t);
    let mut out = Stool { span: free, ..Default::default() };
    let rail = o.rail.min(hi * 0.4).max(3.0 * t.min(12.0));
    let tr = tabs(rail, rail, t.min(rail / 3.0));

    // --- Seitenteil: waagerecht = nach hinten, 0 in der Mitte; dazu die Kanten, auf denen Bretter liegen
    let back = d / 2.0;
    // Stufe: vordere Hälfte, halb so hoch
    let low = if o.step { (h / 2.0 - t).max(2.0 * t) } else { 0.0 };
    let e = if o.step { 0.0 } else { d * 0.07 };
    let outline: Vec<XY> = if o.step {
        vec![[-back, 0.0], [back, 0.0], [back, hi], [0.0, hi], [0.0, low], [-back, low]]
    } else {
        // leicht schräg: unten breiter als oben
        vec![[-back, 0.0], [back, 0.0], [back - e, hi], [e - back, hi]]
    };
    let mut side = area_of(outline);
    // Füße: Bogen in der Mitte
    let leg = (d * 0.2).max(1.5 * t).min(d * 0.35);
    let arc = (if o.step { low * 0.4 } else { hi * 0.3 }).min(d / 2.0 - leg);
    if arc > 8.0 {
        side = cut(side, &[area_of(round_rect(leg - back, -arc, back - leg, arc, (arc * 0.98).min((d - 2.0 * leg) / 2.0 - 0.01)))])?;
    }
    // Zapfen nach oben in Sitz oder Stufen: (von, bis, Höhe)
    let edges: Vec<[f64; 3]> = if o.step { vec![[-back, 0.0, low], [0.0, back, hi]] } else { vec![[e - back, back - e, hi]] };
    let ups: Vec<Vec<XY>> = edges.iter().map(|q| tabs(q[1] - q[0], 140.0, t)).collect();
    let mut tn: Vec<Multi> = vec![];
    for (q, at) in edges.iter().zip(&ups) {
        let l = q[1] - q[0];
        tn.extend(tenons([q[1], q[2]], [q[0], q[2]], &at.iter().map(|a| [l - a[1], l - a[0]]).collect::<Vec<_>>(), t));
    }
    let side = with_tenons(side, &tn, tool)?;

    // --- Leisten: Mitte der Dicke in y, Unterkante; oben stoßen sie an das Brett darüber
    let rails: Vec<XY> = if o.step {
        vec![[0.75 * t - back + t * 0.5, low - rail.min(low * 0.55)], [1.5 * t, hi - rail], [back - 1.5 * t, hi - rail]]
    } else if d > 330.0 || w > 700.0 {
        vec![[-d * 0.2, hi - rail], [d * 0.2, hi - rail]]
    } else {
        vec![[0.0, hi - rail]]
    };
    let mut cuts: Vec<Multi> = vec![];
    let mut kinds: Vec<(f64, Vec<Place>)> = vec![];
    for (i, r) in rails.iter().enumerate() {
        let high = if o.step && i == 0 { rail.min(low * 0.55) } else { rail };
        let at = if high < rail { tabs(high, high, t.min(high / 3.0)) } else { tr.clone() };
        cuts.extend(mortises([r[0], r[1]], true, &at, t, o.play, tool));
        let place = Place::front([t - xs, r[0] + t / 2.0, r[1]]);
        match kinds.iter_mut().find(|k| (k.0 - high).abs() < 1e-9) {
            Some(k) => k.1.push(place),
            None => kinds.push((high, vec![place])),
        }
    }
    // Motiv zwischen Bogen und Leiste
    if o.motif.len() > 2 && o.size > 0.0 {
        let c = if o.step { [back * 0.5, (low + hi - rail) / 2.0] } else { [0.0, (arc.max(0.0) + hi - rail) / 2.0] };
        let room = if o.step { (back - 5.0 * t).min(hi - rail - 1.5 * t - low * 0.6) } else { (hi - rail - arc.max(0.0) - 3.0 * t).min(d - 2.0 * leg) };
        let s = o.size.min(room);
        if s >= (2.0 * tool).max(15.0) {
            out.motif = s;
            let m: Vec<XY> = o.motif.iter().map(|q| [c[0] + q[0] * s, c[1] + q[1] * s]).collect();
            cuts.push(area_of(if tool > 0.0 { soften(&m, tool / 2.0, 0.0) } else { m }));
        }
    }
    let side = plate(side, &cuts)?;
    out.pieces.push(Piece::new("stoolSide", side, vec![Place::side([-xs, 0.0, 0.0]), Place::side([xs - t, 0.0, 0.0])]));

    // --- Sitz oder Stufen: Schlitze über den Seitenteilen
    let nose = if o.step { (0.8 * t).min(20.0) } else { 0.0 };
    for (k, (q, at)) in edges.iter().zip(&ups).enumerate() {
        // Tritt: vorn etwas Überstand, die untere Stufe endet an der oberen Leiste
        let (y0, y1) = if !o.step { (-back, back) } else if k == 0 { (-back - nose, 0.0) } else { (-nose, back) };
        let r = o.radius.min((y1 - y0) * 0.45);
        let body = if o.step && k == 0 {
            // hinten gerade, sie stößt an die Leiste und zwischen den Seitenteilen an nichts
            crate::polyclip::run(crate::polyclip::Op::Intersection, &[area_of(round_rect(-w / 2.0, y0, w / 2.0, y1 + 2.0 * r + 1.0, r)), rect(-w, y0 - 1.0, w, y1)])?
        } else {
            area_of(round_rect(-w / 2.0, y0, w / 2.0, y1, r))
        };
        let mut holes: Vec<Multi> = vec![];
        for x in [t / 2.0 - xs, xs - t / 2.0] {
            holes.extend(mortises([x, q[0]], true, at, t, o.play, tool));
        }
        let grip = o.grip && k + 1 == edges.len() && free > 170.0;
        let mid = (y0 + y1) / 2.0;
        if grip {
            // 110 × 32, neben der Leiste darunter
            let gy = if o.step { mid } else if rails.len() == 1 { (t / 2.0 + 20.0 + 16.0).min(d / 2.0 - 2.0 * t - 16.0) } else { 0.0 };
            holes.push(area_of(round_rect(-55.0, gy - 16.0, 55.0, gy + 16.0, 15.99)));
        }
        if k == 0 {
            // Schrift: beim Hocker vor dem Griffloch
            let b = if !o.step && o.grip && free > 170.0 && rails.len() == 1 { [y0 + 2.0 * t.min(12.0), -t / 2.0] } else if !o.step && o.grip && free > 170.0 { [y0 + 2.0 * t.min(12.0), -26.0] } else { [y0 + (y1 - y0) * 0.22, y1 - (y1 - y0) * 0.22] };
            // Abstand zu den Zapfen, damit sie nicht wie Buchstaben wirken
            let gap = (2.0 * t).min(free * 0.15);
            out.text = (out.pieces.len(), [-free / 2.0 + gap, b[0], free / 2.0 - gap, b[1]]);
        }
        let name = if !o.step { "stoolSeat" } else if k == 0 { "stoolStepLow" } else { "stoolStepTop" };
        out.pieces.push(Piece::new(name, plate(body, &holes)?, vec![Place::flat([0.0, 0.0, q[2]])]));
    }
    for (high, places) in kinds {
        let at = if high < rail { tabs(high, high, t.min(high / 3.0)) } else { tr.clone() };
        let mut tn = tenons([0.0, high], [0.0, 0.0], &at.iter().map(|a| [high - a[1], high - a[0]]).collect::<Vec<_>>(), t);
        tn.extend(tenons([free, 0.0], [free, high], &at, t));
        out.pieces.push(Piece::new("stoolRail", with_tenons(rect(0.0, 0.0, free, high), &tn, tool)?, places));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, span, thinnest};
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { step: false, w: 400.0, d: 280.0, h: 420.0, t: 18.0, play: 0.2, radius: 25.0, inset: 35.0, rail: 80.0, grip: true, motif: circle([0.0, 0.0], 0.5), size: 60.0, tool: 0.0 }
    }
    #[test]
    fn every_stool_fits_together() {
        for step in [false, true] {
            for (w, d, h, t, tool) in [(400.0, 280.0, 420.0, 18.0, 6.0), (400.0, 400.0, 420.0, 18.0, 0.0), (300.0, 200.0, 220.0, 12.0, 3.0), (1000.0, 350.0, 450.0, 27.0, 8.0), (160.0, 100.0, 140.0, 6.0, 0.0)] {
                if step && d < 200.0 {
                    continue;
                }
                let o = Opts { step, w, d: if step { d * 1.4 } else { d }, h, t, tool, ..defaults() };
                let s = stool(&o).unwrap();
                let name = format!("{step} {w} {d} {t}");
                assert_eq!(clash(&s.pieces, t, 0.05), None, "{name}");
                for p in &s.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    // am schmalsten ist es zwischen Leistenzapfen und Oberkante, dort liegt der Sitz auf
                    assert!(th.0 > 0.5 * t, "{name} {}: {th:?}", p.name);
                }
                // die höchste Fläche liegt genau auf der gewünschten Höhe
                let top = s.pieces.iter().filter(|p| p.name.starts_with("stoolS") && p.at[0].n()[2] > 0.5).map(|p| p.at[0].o[2] + t).fold(0.0, f64::max);
                assert!((top - h).abs() < 1e-9, "{name}: {top}");
                // alles steht auf dem Boden
                assert!(span(&s.pieces[0].area)[1].abs() < 1e-9);
                assert!(s.motif > 0.0 || h < 230.0, "{name}: {}", s.motif);
            }
        }
    }
    /// von Hand: 400 breit, 35 eingerückt, 18 dick → 400 − 70 − 36 = 294 frei
    #[test]
    fn sizes_by_hand() {
        let s = stool(&defaults()).unwrap();
        assert_eq!(s.span, 294.0);
        let r = s.pieces.iter().find(|p| p.name == "stoolRail").unwrap();
        assert!((span(&r.area)[2] - span(&r.area)[0] - 330.0).abs() < 1e-6, "{:?}", span(&r.area));
        assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 4);
        // Tritt: zwei Seiten, zwei Stufen, drei Leisten; untere Stufe auf halber Höhe
        let s = stool(&Opts { step: true, d: 400.0, ..defaults() }).unwrap();
        assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 7);
        let low = s.pieces.iter().find(|p| p.name == "stoolStepLow").unwrap();
        assert_eq!(low.at[0].o[2] + 18.0, 210.0);
    }
}
