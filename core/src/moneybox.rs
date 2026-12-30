//! SPARDOSE: eine Kiste mit Zinken oder eine Figur aus Schichten auf einem Sockel (vorn, Scheibe, Ringe, hinten). Oben ist der
//! Schlitz für die Münzen, vorn ein Fenster, hinten unten die Öffnung zum Leeren.
use crate::contours::{join, ALL};
use crate::boxpattern::tile;
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, span, tidy, union, XY};
use crate::kit::{closed_box, plate, Piece, Place};
use crate::motifs::{bounds, finer, gap, put, widest};
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, polygon_area};
use crate::seasonshapes::{ellipse, stroke};

/// eigene Formen (`pig` = Sparschwein von der Seite) und dahinter alle übrigen Figuren aus contours.rs
const OWN: [&str; 6] = ["box", "pig", "house", "heart", "round", "frame"];
/// ohne die Kiste mit Fächern (moneysplit.rs): Das Fenster hat seine eigene Liste
#[cfg(test)]
pub const BODIES: [&str; ALL.len() + 3] = join(&OWN, &["pig", "house", "heart"]);
pub const WINDOWS: [&str; ALL.len() + 1] = join(&["shape", "round", "none"], &["flower", "bunny"]);
/// Öffnung hinten: Stopfen aus Gummi, Deckel mit zwei Schrauben, keine
pub const DOORS: [&str; 3] = ["plug", "cover", "none"];
/// Loch für die Schrauben des Deckels (M3)
const SCREW: f64 = 3.4;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub body: String,
    pub w: f64,
    pub h: f64,
    /// Kiste: Tiefe außen; Figur: Platz innen von vorn nach hinten
    pub d: f64,
    pub deep: f64,
    /// Rand um das Innere (Figur) oder um das Fenster (Kiste)
    pub rim: f64,
    /// Höhe des Sockels oder des Streifens für den Text
    pub foot: f64,
    /// Schlitz: Länge und Breite
    pub slot: XY,
    pub window: String,
    /// Dicke der Scheibe
    pub pane: f64,
    pub door: String,
    pub hole: f64,
    pub t: f64,
    pub finger: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Bank {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Text
    pub text: (usize, [f64; 4]),
    pub size: [f64; 3],
    /// so breit wird der Schlitz (Figur: ganze Schichten)
    pub slot: f64,
    /// Schichten zwischen vorn und hinten
    pub layers: usize,
    /// Höhe des Innenraums unter dem Schlitz
    pub room: f64,
    /// Größe des Fensters, 0 = keins
    pub window: f64,
    /// Mitte des Schlitzes (Kiste: ab der linken Ecke): beim Wal über dem Bauch
    #[cfg_attr(not(test), allow(dead_code))]
    pub slot_x: f64,
}

fn largest(ring: &[XY], d: f64) -> Option<Vec<XY>> {
    offset_polygon(ring, d, 0.01).into_iter().filter(|r| r.len() > 2).max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).map(tidy)
}
/// … bei den Figuren aus contours.rs ohne Schlitze unter `e` × 2 (Hasenohren): erst weiter nach innen, dann zurück
fn roomy(o: &Opts, ring: &[XY], d: f64, e: f64) -> Option<Vec<XY>> {
    if OWN.contains(&o.body.as_str()) || o.body == "split" { largest(ring, -d) } else { largest(&largest(ring, -d - e)?, e) }
}
/// Sparschwein von der Seite, etwa 1 breit: Umriss (Körper, Kopf, Beine, Schwanz), Bauch, Auge und Nasenlöcher
fn pig() -> Result<(Vec<XY>, Vec<XY>, Vec<Multi>), String> {
    let belly = ellipse(0.04, 0.0, 0.40, 0.30, 0.0, 144);
    let at = |x: f64, y: f64, rx: f64, ry: f64| area_of(ellipse(x, y, rx, ry, 0.0, 96));
    let mut parts = vec![at(-0.33, 0.05, 0.19, 0.19), area_of(round_rect(-0.60, -0.05, -0.40, 0.13, 0.05))];
    // Ohr, nach vorn geneigt
    parts.push(area_of(vec![[-0.36, 0.17], [-0.17, 0.17], [-0.36, 0.37]]));
    for x in [-0.24, 0.16] {
        parts.push(area_of(vec![[x, -0.44], [x + 0.13, -0.44], [x + 0.15, -0.05], [x - 0.02, -0.05]]));
    }
    // Schwanz: ein Bogen nach oben
    for i in 0..14 {
        let p = |k: usize| { let a = -1.5 + k as f64 * 0.27; [0.475 + 0.065 * a.cos(), 0.125 + 0.065 * a.sin()] };
        parts.push(stroke(p(i), p(i + 1), 0.045));
    }
    parts.push(stroke([0.38, 0.07], [0.48, 0.06], 0.045));
    let body = union(area_of(belly.clone()), &parts)?;
    let ring = body.iter().map(|p| p[0].clone()).max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).unwrap_or_default();
    let marks = vec![at(-0.40, 0.11, 0.02, 0.026), at(-0.555, 0.065, 0.013, 0.022), at(-0.555, 0.015, 0.013, 0.022)];
    Ok((ring, belly, marks))
}
/// Figur auf der Höhe `y0` mitten über x = 0, höchstens w × h: Umriss, der Teil mit dem Innenraum, Gravuren
fn figure(o: &Opts, y0: f64, w: f64, h: f64) -> Result<(Vec<XY>, Vec<XY>, Vec<Multi>), String> {
    let fit = |ring: &[XY], all: [f64; 4]| -> Vec<XY> {
        let k = (w / (all[2] - all[0])).min(h / (all[3] - all[1]));
        ring.iter().map(|q| [(q[0] - (all[0] + all[2]) / 2.0) * k, y0 + (q[1] - all[1]) * k]).collect()
    };
    Ok(match o.body.as_str() {
        "pig" => {
            let (ring, belly, marks) = pig()?;
            let b = bounds(&ring);
            let shift = |m: &Multi| m.iter().map(|p| p.iter().map(|r| fit(r, b)).collect()).collect();
            // Ecken weich, damit das Schwein nicht aus Kreisen zusammengesetzt aussieht
            let ring = soften(&fit(&ring, b), 0.007 * w, 0.012 * w);
            (tidy(ring), fit(&belly, b), marks.iter().map(shift).collect())
        }
        "heart" => {
            let r = finer(&tile("heart").unwrap_or_default(), 4);
            let r = fit(&r, bounds(&r));
            (r.clone(), r, vec![])
        }
        "round" => {
            let r = w.min(h) / 2.0;
            let c = circle([0.0, y0 + r], r);
            (c.clone(), c, vec![])
        }
        "house" => {
            let e = w / 2.0;
            let r = vec![[-e, y0], [e, y0], [e, y0 + 0.52 * h], [0.0, y0 + h], [-e, y0 + 0.52 * h]];
            let r = soften(&r, 4.0, 0.0);
            (r.clone(), r, vec![])
        }
        "frame" => {
            let r = round_rect(-w / 2.0, y0, w / 2.0, y0 + h, (0.06 * w).max(4.0));
            (r.clone(), r, vec![])
        }
        id => {
            let r = crate::contours::contour(id, 200.0).ok_or("shape")?;
            let r = fit(&r, bounds(&r));
            (r.clone(), r, vec![])
        }
    })
}
/// Öffnung hinten in der Mitte bei `c`: Loch in der Rückwand und bei Bedarf der Deckel dazu (Mitte 0)
pub(crate) fn opening(o: &Opts, c: XY) -> (Vec<Multi>, Option<Multi>) {
    if o.door == "none" {
        return (vec![], None);
    }
    let mut holes = vec![area_of(circle(c, o.hole / 2.0))];
    if o.door != "cover" {
        return (holes, None);
    }
    let (x, r) = (o.hole / 2.0 + 8.0, (SCREW / 2.0).max(o.tool / 2.0));
    let two = |c: XY| [-x, x].map(|d| area_of(circle([c[0] + d, c[1]], r)));
    holes.extend(two(c));
    let (a, b) = (x + 8.0, o.hole / 2.0 + 5.0);
    (holes, cut(area_of(round_rect(-a, -b, a, b, 8.0)), &two([0.0, 0.0])).ok())
}
/// Fenster in der Form `ring`; `inset` = bei „wie die Figur“ so viel kleiner
pub(crate) fn window(o: &Opts, ring: &[XY], inset: f64) -> Option<Vec<XY>> {
    // Platz für den Fräser in den Ecken, und Spitzen aus Holz (Kerbe im Herz) werden etwas rund
    let soft = |r: Vec<XY>| tidy(soften(&r, o.tool / 2.0, 0.6));
    match o.window.as_str() {
        "none" => None,
        "shape" => roomy(o, ring, inset, 3.0).map(soft),
        "round" => {
            let (c, r) = widest(ring);
            Some(circle(c, r - inset))
        }
        k => {
            // so groß, wie das Motiv ganz hineinpasst
            let form = if k == "heart" { finer(&tile(k)?, 4) } else { tile(k)? };
            let (c, r) = widest(ring);
            let fits = |s: f64| put(&form, c, s, 0.0).iter().all(|q| gap(ring, *q) >= inset);
            let (mut lo, mut hi) = (0.0, 4.0 * r);
            for _ in 0..40 {
                let m = (lo + hi) / 2.0;
                if fits(m) { lo = m } else { hi = m }
            }
            (lo > 1.0).then(|| soft(put(&form, c, lo, 0.0)))
        }
    }
}

pub fn bank(o: &Opts) -> Result<Bank, String> {
    if o.body == "box" { boxed(o) } else { layered(o) }
}

fn boxed(o: &Opts) -> Result<Bank, String> {
    let (w, d, h, t) = (o.w, o.d, o.h, o.t);
    let list = closed_box(w, d, h, t, o.finger, o.play, o.tool)?;
    let mut out = Bank { size: [w, d, h], slot: o.slot[1], room: h - 2.0 * t, slot_x: w / 2.0, ..Default::default() };
    let with = o.window != "none";
    let mut pane = None;
    for (i, (area, _, at)) in list.into_iter().enumerate() {
        let (name, mut holes) = (["moneyFront", "moneySide", "moneyBack", "moneySide", "moneyTop", "moneyBase"][i], vec![]);
        match i {
            0 if with => {
                // Platz für das Fenster: überall `rim` von den Wänden weg, unten bleibt der Streifen für den Text
                let e = t + o.rim;
                let field = round_rect(e, t + o.foot.max(o.rim), w - e, h - e, 6.0f64.min(0.2 * (w - 2.0 * e)));
                let win = window(o, &field, 0.0).ok_or("window")?;
                let b = bounds(&win);
                if b[2] - b[0] < 12.0 || b[3] - b[1] < 12.0 {
                    return Err("window".into());
                }
                out.window = (b[2] - b[0]).min(b[3] - b[1]);
                // Scheibe innen dahinter, 6 mm größer als das Fenster
                let s = [(b[0] - 6.0).max(t + 1.0), (b[1] - 6.0).max(t + 1.0), (b[2] + 6.0).min(w - t - 1.0), (b[3] + 6.0).min(h - t - 1.0)];
                pane = Some((round_rect(0.0, 0.0, s[2] - s[0], s[3] - s[1], 3.0), [s[0], s[1]]));
                holes.push(area_of(win));
            }
            2 if o.door != "none" => {
                let c = [w / 2.0, t + 4.0 + o.hole / 2.0 + if o.door == "cover" { 5.0 } else { 0.0 }];
                let (q, lid) = opening(o, c);
                holes.extend(q);
                if let Some(lid) = lid {
                    // außen vor der Rückwand; von hinten gesehen steht x andersherum
                    out.pieces.push(Piece::new("moneyLid", lid, vec![Place { o: [w - c[0], d, c[1]], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }]));
                }
            }
            4 => {
                let (a, b) = (o.slot[0] / 2.0, o.slot[1] / 2.0);
                holes.push(area_of(round_rect(w / 2.0 - a, d / 2.0 - b, w / 2.0 + a, d / 2.0 + b, b)));
            }
            _ => {}
        }
        let area = plate(area, &holes)?;
        // die beiden Seiten sind gleich
        match out.pieces.iter_mut().find(|p| p.name == name) {
            Some(p) => p.at.push(at),
            None => out.pieces.push(Piece::new(name, area, vec![at])),
        }
    }
    let e = t + 5.0;
    out.text = (0, if with { [e, e, w - e, t + o.foot - 3.0] } else { [e, 0.3 * h, w - e, 0.7 * h] });
    if let Some((r, at)) = pane {
        out.pieces.push(Piece::new("moneyPane", area_of(r), vec![Place::front([at[0], t + o.pane, at[1]])]));
    }
    Ok(out)
}

fn layered(o: &Opts) -> Result<Bank, String> {
    let (w, h, t) = (o.w, o.h, o.t);
    let flat = matches!(o.body.as_str(), "house" | "frame");
    // Figur steckt so weit im Sockel, dass auch eine Spitze oder ein Kreis breit aufsitzt
    // (aber nicht so tief, dass das Fenster in den Streifen für den Text ragt)
    let sink = if flat { 1.0 } else if o.body == "pig" { 3.0 } else { (0.14 * (h - o.foot)).min(o.rim + 3.0) };
    let (fw, pw) = if flat { (w - 12.0, w) } else { (w, 0.78 * w) };
    let y0 = o.foot - sink;
    if fw < 40.0 || h - y0 < 40.0 {
        return Err("small".into());
    }
    let (ring, inner, marks) = figure(o, y0, fw, h - y0)?;
    let base = area_of(round_rect(-pw / 2.0, 0.0, pw / 2.0, o.foot, 4.0f64.min(o.foot / 3.0)));
    // gerade Seiten gehen ohne Kerbe in den Sockel über
    let outer = union(area_of(ring), &if flat { vec![base, rect(-fw / 2.0, o.foot / 2.0, fw / 2.0, o.foot + 9.0)] } else { vec![base] })?;
    // zwischen Figur und Sockel bleiben sonst winzige Löcher (Zacken der Sonne, Saum vom Gespenst)
    let outer: Multi = if OWN.contains(&o.body.as_str()) { outer } else { outer.into_iter().map(|p| p.into_iter().take(1).collect()).collect() };
    let hollow = roomy(o, &inner, o.rim, 4.0).ok_or("small")?;
    let (c, r) = widest(&hollow);
    if r < 0.55 * o.slot[0] {
        return Err("small".into());
    }
    let whole = span(&outer);
    // so viele Schichten bilden den Schlitz und den Raum
    let open = ((o.slot[1] / t - 0.05).ceil() as usize).max(1);
    let k = ((o.deep / t).round() as usize).max(open);
    let closed = k - open;
    let plain = cut(outer.clone(), &[area_of(hollow.clone())])?;
    // bei einer Figur, die links und rechts nicht gleich ist, sitzt der Schlitz über der weitesten Stelle
    let sx = if OWN.contains(&o.body.as_str()) || c[0].abs() < 0.03 * w { 0.0 } else { c[0] };
    let gapped = cut(plain.clone(), &[rect(sx - o.slot[0] / 2.0, c[1], sx + o.slot[0] / 2.0, whole[3] + 1.0)])?;
    let (mut front, mut back) = (outer.clone(), outer.clone());
    let mut out = Bank { slot: open as f64 * t, layers: k, slot_x: sx, ..Default::default() };
    let hb = bounds(&hollow);
    out.room = hb[3] - hb[1];
    if let Some(win) = window(o, &hollow, 3.0) {
        let b = bounds(&win);
        out.window = (b[2] - b[0]).min(b[3] - b[1]);
        front = cut(front, &[area_of(win)])?;
    }
    let mut lid = None;
    if o.door != "none" {
        // so tief wie möglich, das ganze Loch liegt im Hohlraum
        let need = o.hole / 2.0 + 2.0;
        let y = (0..200).map(|i| hb[1] + i as f64 / 200.0 * (hb[3] - hb[1])).find(|y| gap(&hollow, [c[0], *y]) >= need).ok_or("hole")?;
        let (q, l) = opening(o, [c[0], y]);
        back = cut(back, &q)?;
        lid = l.map(|l| (l, y));
    }
    // --- Lagen von vorn (y = 0) nach hinten
    let mut y = t;
    let mut p = Piece::new("moneyFront", front, vec![Place::front([0.0, y, 0.0])]);
    p.marks = marks.concat();
    out.pieces.push(p);
    if out.window > 0.0 {
        y += o.pane;
        out.pieces.push(Piece::new("moneyPane", outer.clone(), vec![Place::front([0.0, y, 0.0])]));
    }
    let mut rings: [Vec<Place>; 2] = Default::default();
    for i in 0..k {
        y += t;
        // die Schichten mit Schlitz liegen in der Mitte
        rings[(i >= closed / 2 && i < closed / 2 + open) as usize].push(Place::front([0.0, y, 0.0]));
    }
    let [a, b] = rings;
    if !a.is_empty() {
        out.pieces.push(Piece::new("moneyRing", plain, a));
    }
    out.pieces.push(Piece::new("moneySlot", gapped, b));
    y += t;
    out.pieces.push(Piece::new("moneyBack", back, vec![Place::front([0.0, y, 0.0])]));
    out.size = [whole[2] - whole[0], y, whole[3]];
    if let Some((l, z)) = lid {
        out.pieces.push(Piece::new("moneyLid", l, vec![Place::front([c[0], y + t, z])]));
    }
    out.text = (0, [-pw / 2.0 + 6.0, 3.5, pw / 2.0 - 6.0, o.foot - 3.5]);
    Ok(out)
}

#[cfg(test)]
pub(crate) fn defaults(body: &str) -> Opts {
    let o = Opts { body: body.into(), w: 160.0, h: 160.0, d: 100.0, deep: 24.0, rim: 12.0, foot: 24.0, slot: [32.0, 4.0], window: "shape".into(), pane: 4.0, door: "plug".into(), hole: 35.0, t: 4.0, finger: 14.0, play: 0.1, tool: 0.0 };
    if body == "box" { Opts { w: 110.0, h: 130.0, ..o } } else { o }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, thinnest};
    use crate::kit::clash;

    #[test]
    fn every_bank_goes_together() {
        let one = |body: &str, window: &str, (door, t, tool): (&str, f64, f64)| -> Result<(), String> {
            let o = Opts { window: window.into(), door: door.into(), t, pane: t, tool, ..defaults(body) };
            let s = bank(&o)?;
            if let Some(c) = clash(&s.pieces, t, 0.03) {
                return Err(format!("{c:?}"));
            }
            for p in &s.pieces {
                let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                if p.area.len() != 1 || th.0 <= 2.9 {
                    return Err(format!("{}: {} pieces, {th:?}", p.name, p.area.len()));
                }
            }
            let q = s.text.1;
            if (s.window > 0.0) != (window != "none") || q[2] - q[0] <= 60.0 || q[3] - q[1] <= 9.0 {
                return Err(format!("window {} text {q:?}", s.window));
            }
            Ok(())
        };
        let sets = [("plug", 4.0, 0.0), ("cover", 3.0, 0.0), ("none", 6.0, 3.0)];
        let mut bad = vec![];
        for (i, body) in BODIES.into_iter().enumerate() {
            for (k, window) in WINDOWS.into_iter().enumerate() {
                // die eigenen Formen mit allem, die übrigen mit jedem siebten Fenster und allen Türen
                if !OWN.contains(&body) && k > 0 && (i + k) % 7 > 0 {
                    continue;
                }
                for (j, set) in sets.into_iter().enumerate() {
                    if OWN.contains(&body) || k == 0 || (i + k) / 7 % 3 == j {
                        bad.extend(one(body, window, set).err().map(|e| format!("{body} {window} {}: {e}", set.0)));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    /// von Hand: 24 mm Raum sind sechs Schichten zu 4 mm, eine davon hat den Schlitz; aus 3 mm sind es acht, zwei davon mit Schlitz.
    /// Tiefe: vorn 4, Scheibe 2, sechs mal 4, hinten 4 = 34
    #[test]
    fn layers_by_hand() {
        let s = bank(&Opts { pane: 2.0, ..defaults("frame") }).unwrap();
        assert_eq!((s.layers, s.slot, s.size), (6, 4.0, [160.0, 34.0, 160.0]));
        let of = |s: &Bank, n: &str| s.pieces.iter().find(|p| p.name == n).map_or(0, |p| p.at.len());
        assert_eq!((of(&s, "moneyRing"), of(&s, "moneySlot")), (5, 1));
        let s = bank(&Opts { t: 3.0, ..defaults("frame") }).unwrap();
        assert_eq!((s.layers, s.slot, of(&s, "moneyRing"), of(&s, "moneySlot")), (8, 6.0, 6, 2));
        // der Rahmen steht 12 schmaler auf dem Sockel, innen bleiben 160 − 12 − 24 breit und 160 − 23 − 24 hoch
        assert!((s.room - 113.0).abs() < 0.01, "{}", s.room);
        // ohne Fenster gibt es keine Scheibe
        assert_eq!(of(&bank(&Opts { window: "none".into(), ..defaults("pig") }).unwrap(), "moneyPane"), 0);
    }
    /// durch den Schlitz fällt eine Münze (Ø 25,75) bis in den Raum: kein Teil liegt ihr im Weg
    #[test]
    fn a_coin_falls_in() {
        for body in BODIES {
            let o = defaults(body);
            let s = bank(&o).unwrap();
            let (y, x) = (if body == "box" { o.d / 2.0 } else { s.pieces.iter().find(|p| p.name == "moneySlot").unwrap().at[0].o[1] - 2.0 }, s.slot_x);
            for z in 0..60 {
                let p = [x, y, s.size[2] + 1.0 - z as f64];
                for q in &s.pieces {
                    for a in &q.at {
                        for dx in [-12.9, 0.0, 12.9] {
                            let l = a.back([p[0] + dx, p[1], p[2]]);
                            assert!(!(l[2] > 0.0 && l[2] < o.t && crate::kit::inside(&q.area, l[0], l[1])), "{body}: {} at {p:?}", q.name);
                        }
                    }
                }
            }
        }
    }
    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let l = BODIES.into_iter().skip(1).flat_map(|b| bank(&Opts { window: "shape".into(), rim: 10.0, w: 170.0, h: 150.0, ..defaults(b) }).map(|s| s.pieces).unwrap_or_default()).filter(|p| ["moneyFront", "moneySlot", "moneyBack"].contains(&p.name));
        crate::flatkit::sheet("look.svg", &l.map(|p| (p.area, p.marks)).collect::<Vec<_>>());
    }
    #[test]
    fn the_pig_looks_like_one() {
        let s = bank(&defaults("pig")).unwrap();
        assert!(s.size[0] > 150.0 && s.pieces[0].marks.len() == 3, "{:?}", s.size);
        // Fenster im Bauch: der Innenraum ist groß genug
        assert!(s.window > 45.0, "{}", s.window);
        assert!(material(&s.pieces[0].marks) > 20.0);
    }
    #[test]
    fn too_small_is_refused() {
        assert!(bank(&Opts { w: 60.0, h: 70.0, ..defaults("pig") }).is_err());
        assert!(bank(&Opts { hole: 90.0, ..defaults("heart") }).is_err());
    }
}
