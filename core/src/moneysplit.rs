//! SPARDOSE MIT FÄCHERN: eine Kiste mit Zwischenwänden, je Fach ein Schlitz oben, ein Fenster vorn und eine Öffnung hinten – zum Beispiel
//! für Sparen, Ausgeben und Schenken. Gleiche Lage und gleiche Teile wie die Kiste in moneybox.rs.
use crate::flatkit::{area_of, rect, round_rect, XY};
use crate::kit::{closed_box, mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::moneybox::{opening, window, Bank, Opts};
use crate::motifs::bounds;

#[derive(Clone, Debug, Default)]
pub struct Split {
    pub bank: Bank,
    /// Feld für das Wort unter jedem Fenster, von links nach rechts
    pub texts: Vec<[f64; 4]>,
    /// Breite eines Fachs
    #[cfg_attr(not(test), allow(dead_code))]
    pub cell: f64,
}

/// Breite, die `n` Fächer mindestens brauchen
pub fn least(o: &Opts, n: usize) -> f64 {
    let hole = if o.door == "none" { 0.0 } else { o.hole + if o.door == "cover" { 12.0 } else { 6.0 } };
    let glass = if o.window == "none" { 0.0 } else { 16.0 + 2.0 * o.rim.min(6.0) };
    n as f64 * (o.slot[1] + 10.0).max(hole).max(glass).max(4.0 * o.t) + (n + 1) as f64 * o.t
}
pub fn split(o: &Opts, n: usize) -> Result<Split, String> {
    let n = n.clamp(2, 6);
    let (w, d, h, t) = (o.w, o.d, o.h, o.t);
    if w < least(o, n) - 1e-9 {
        return Err("small".into());
    }
    let cell = (w - (n + 1) as f64 * t) / n as f64;
    // linke Kante von Fach i
    let x = |i: usize| t + i as f64 * (cell + t);
    // der Schlitz liegt quer, wenn er im Fach keinen Platz hat
    let turned = o.slot[0] + 8.0 > cell;
    if turned && o.slot[0] + 8.0 > d - 2.0 * t {
        return Err("small".into());
    }
    // der Deckel ist mit seinen Schrauben 32 mm breiter als das Loch: in schmalen Fächern steht er hochkant
    let cover = o.door == "cover";
    let upright = cover && cell + t < o.hole + 34.0;
    let sill = if upright { 16.0 } else if cover { 5.0 } else { 0.0 };
    if o.door != "none" && o.hole + 2.0 * sill + 4.0 > h - 2.0 * t {
        return Err("small".into());
    }
    let mut out = Split { cell, bank: Bank { size: [w, d, h], slot: o.slot[1], room: h - 2.0 * t, ..Default::default() }, ..Default::default() };
    let high = h - 2.0 * t;
    let at = tabs(high, 70.0, t);
    let mut panes = vec![];
    for (i, (area, _, place)) in closed_box(w, d, h, t, o.finger, o.play, o.tool)?.into_iter().enumerate() {
        let name = ["moneyFront", "moneySide", "moneyBack", "moneySide", "moneyTop", "moneyBase"][i];
        let mut holes = vec![];
        for k in 0..n {
            let (a, c) = (x(k), x(k) + cell / 2.0);
            match i {
                0 if o.window != "none" => {
                    let e = o.rim.min(6.0).max(3.0);
                    let field = round_rect(a + e, t + o.foot.max(e), a + cell - e, h - t - e, 6.0f64.min(0.2 * (cell - 2.0 * e)));
                    let win = window(o, &field, 0.0).ok_or("window")?;
                    let b = bounds(&win);
                    if b[2] - b[0] < 10.0 || b[3] - b[1] < 10.0 {
                        return Err("window".into());
                    }
                    out.bank.window = (b[2] - b[0]).min(b[3] - b[1]);
                    let s = [(b[0] - 6.0).max(a + 1.0), (b[1] - 6.0).max(t + 1.0), (b[2] + 6.0).min(a + cell - 1.0), (b[3] + 6.0).min(h - t - 1.0)];
                    panes.push(s);
                    holes.push(area_of(win));
                }
                // von hinten gesehen steht x andersherum
                2 if o.door != "none" => {
                    let q = [w - c, t + 4.0 + o.hole / 2.0 + sill];
                    let (mut cuts, lid) = opening(o, q);
                    if upright {
                        cuts.iter_mut().flatten().flatten().flatten().for_each(|p| *p = [q[0] - (p[1] - q[1]), q[1] + (p[0] - q[0])]);
                    }
                    holes.extend(cuts);
                    if let Some(lid) = lid {
                        let (u, v) = if upright { ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]) } else { ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]) };
                        let p = Place { o: [c, d, q[1]], u, v };
                        match out.bank.pieces.iter_mut().find(|p| p.name == "moneyLid") {
                            Some(q) => q.at.push(p),
                            None => out.bank.pieces.push(Piece::new("moneyLid", lid, vec![p])),
                        }
                    }
                }
                4 => {
                    let (a, b) = (o.slot[0] / 2.0, o.slot[1] / 2.0);
                    let (a, b): (f64, f64) = if turned { (b, a) } else { (a, b) };
                    holes.push(area_of(round_rect(c - a, d / 2.0 - b, c + a, d / 2.0 + b, a.min(b))));
                }
                _ => {}
            }
            // Zapfen der Zwischenwände in Vorder- und Rückseite
            if k > 0 && (i == 0 || i == 2) {
                let m = x(k) - t / 2.0;
                holes.extend(mortises([if i == 0 { m } else { w - m }, t], true, &at, t, o.play, o.tool));
            }
        }
        let area = plate(area, &holes)?;
        match out.bank.pieces.iter_mut().find(|p| p.name == name) {
            Some(p) => p.at.push(place),
            None => out.bank.pieces.push(Piece::new(name, area, vec![place])),
        }
    }
    // --- Zwischenwände: u = y, v = z
    let deep = d - 2.0 * t;
    let mut q = tenons([deep, 0.0], [deep, high], &at, t);
    q.extend(tenons([0.0, high], [0.0, 0.0], &at.iter().rev().map(|q| [high - q[1], high - q[0]]).collect::<Vec<XY>>(), t));
    out.bank.pieces.push(Piece::new("moneyWall", with_tenons(rect(0.0, 0.0, deep, high), &q, o.tool)?, (1..n).map(|k| Place::side([x(k) - t, t, t])).collect()));
    if let Some(s) = panes.first() {
        let g = round_rect(0.0, 0.0, s[2] - s[0], s[3] - s[1], 3.0);
        out.bank.pieces.push(Piece::new("moneyPane", area_of(g), panes.iter().map(|s| Place::front([s[0], t + o.pane, s[1]])).collect()));
    }
    out.texts = (0..n)
        .map(|k| (x(k) + 1.5, x(k) + cell - 1.5))
        .map(|(a, b)| if o.window == "none" { [a, 0.3 * h, b, 0.7 * h] } else { [a, t + 3.0, b, t + o.foot - 2.0] })
        .collect();
    out.bank.text = (out.bank.pieces.iter().position(|p| p.name == "moneyFront").unwrap_or(0), out.texts[0]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { body: "box".into(), w: 180.0, h: 110.0, d: 75.0, deep: 40.0, rim: 6.0, foot: 20.0, slot: [30.0, 3.5], window: "shape".into(), pane: 2.0, door: "plug".into(), hole: 35.0, t: 4.0, finger: 12.0, play: 0.1, tool: 0.0 }
    }
    #[test]
    fn every_split_box_fits_together() {
        for (n, w, t, tool, window, door) in [(3, 180.0, 4.0, 0.0, "shape", "plug"), (2, 160.0, 6.0, 3.0, "heart", "cover"), (4, 300.0, 6.0, 2.0, "round", "none"), (6, 330.0, 3.0, 0.0, "star", "plug"), (3, 200.0, 4.0, 0.0, "none", "plug"), (4, 236.0, 4.0, 0.0, "shape", "cover"), (6, 318.0, 4.0, 3.0, "round", "cover")] {
            let o = Opts { w, t, tool, window: window.into(), door: door.into(), ..defaults() };
            let name = format!("{n} {w} {window} {door}");
            let m = split(&o, n).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&m.bank.pieces.iter().filter(|p| p.name != "moneyPane").cloned().collect::<Vec<_>>(), t, 0.05), None, "{name}");
            assert_eq!(m.texts.len(), n);
            for p in &m.bank.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 2.0, "{name} {}: {th:?}", p.name);
                let count = match p.name { "moneyWall" => n - 1, "moneySide" => 2, "moneyLid" | "moneyPane" => n, _ => 1 };
                assert_eq!(p.at.len(), count, "{name} {}", p.name);
            }
        }
    }
    /// hochkant liegen die Schrauben des Deckels genau über den Löchern in der Rückwand
    #[test]
    fn upright_covers_meet_their_screws() {
        for (n, w) in [(4, 236.0), (2, 200.0)] {
            let o = Opts { w, door: "cover".into(), ..defaults() };
            let m = split(&o, n).unwrap();
            let part = |k: &str| m.bank.pieces.iter().find(|p| p.name == k).unwrap();
            // Mitte der kleinen Löcher (Ø unter 6) im Raum
            let small = |p: &Piece, at: &Place| -> Vec<[f64; 2]> {
                p.area[0][1..].iter().map(|r| bounds(&r[..r.len() - 1])).filter(|b| (b[2] - b[0]).max(b[3] - b[1]) < 6.0).map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]).map(|q| [at.o[0] + q[0] * at.u[0] + q[1] * at.v[0], at.o[2] + q[0] * at.u[2] + q[1] * at.v[2]]).collect()
            };
            let back = small(part("moneyBack"), &part("moneyBack").at[0]);
            let lids: Vec<[f64; 2]> = part("moneyLid").at.iter().flat_map(|at| small(part("moneyLid"), at)).collect();
            assert_eq!((back.len(), lids.len()), (2 * n, 2 * n));
            assert!(lids.iter().all(|q| back.iter().any(|p| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6)), "{n}: {back:?} {lids:?}");
        }
    }
    /// von Hand: 180 − 4 · 4 = 164 für drei Fächer
    #[test]
    fn sizes_by_hand() {
        let m = split(&defaults(), 3).unwrap();
        assert!((m.cell - 164.0 / 3.0).abs() < 1e-9);
        // je Fach 35 + 6 für den Stopfen, dazu vier Wände
        assert_eq!(least(&defaults(), 3), 3.0 * 41.0 + 16.0);
        assert!(split(&Opts { w: 130.0, ..defaults() }, 3).is_err());
    }
}
