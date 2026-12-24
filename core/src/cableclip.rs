//! KABELHALTER in drei Arten: `comb` = Kamm, in den die Kabel von oben eingelegt werden (auf einem Sockel oder flach an der Wand),
//! `winder` = Aufwickler, `tag` = Schildchen zum Aufstecken. Lose Teile liegen in der 3D-Ansicht nebeneinander auf dem Tisch.
use crate::flatkit::{area_of, circle, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["comb", "winder", "tag"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Kabel im Kamm oder Zahl der losen Teile
    pub n: usize,
    /// Durchmesser des Kabels
    pub cable: f64,
    /// Holz zwischen zwei Kabeln und um das Loch
    pub web: f64,
    /// Öffnung enger als das Kabel, damit es nicht herausrutscht
    pub snap: bool,
    /// comb: flach an der Wand statt auf einem Sockel
    pub wall: bool,
    /// Größe eines losen Teils; comb: Höhe des Kamms und Tiefe des Sockels
    pub w: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Cables {
    pub pieces: Vec<Piece>,
    /// Breite, Tiefe, Höhe (lose Teile: Breite, Höhe, Dicke)
    pub size: [f64; 3],
    /// Felder für Texte: Teil und Rechteck
    pub text: Vec<(usize, [f64; 4])>,
    /// Weite der Öffnung
    pub mouth: f64,
}

/// kleinste Maße (w, h), mit denen das Teil hält und noch Platz für einen Text bleibt
pub fn least_size(o: &Opts) -> XY {
    let (d, web) = (o.cable, o.web);
    match o.kind.as_str() {
        "winder" => [2.0 * (d + 2.0 * web) + (3.0 * d).max(15.0), 2.0 * (1.5 * d + 2.0 * web) + 20.0],
        "tag" => [d + 2.0 * web + 15.0, d + 2.0 * web],
        _ => [(1.8 * o.t).max(9.0) + 0.5 * o.t + 14.0, 2.2 * d + web + if o.wall { 0.0 } else { 2.0 * o.t }],
    }
}

/// Loch Ø d um `c` mit einem Schlitz der Breite `m`, der in Richtung `dir` bis zum Abstand `to` reicht
fn keyhole(c: XY, d: f64, m: f64, dir: XY, to: f64) -> Vec<Multi> {
    let (h, n) = (m / 2.0, [-dir[1], dir[0]]);
    let p = |s: f64, q: f64| [c[0] + dir[0] * s + n[0] * q, c[1] + dir[1] * s + n[1] * q];
    vec![area_of(circle(c, d / 2.0)), area_of(vec![p(0.0, -h), p(to, -h), p(to, h), p(0.0, h)])]
}
/// alle Kanten etwas runden, damit das Kabel nicht scheuert (nur der Umriss, Löcher bleiben)
fn smooth(m: Multi, r: f64, tool: f64) -> Multi {
    m.into_iter()
        .map(|p| {
            let mut p = p.into_iter();
            let mut out = area_of(soften(&p.next().unwrap_or_default(), r, tool / 2.0)).remove(0);
            out.extend(p);
            out
        })
        .collect()
}

pub fn cables(o: &Opts) -> Result<Cables, String> {
    let mouth = if o.snap { 0.75 * o.cable } else { o.cable };
    let r = (0.25 * o.web).min(1.5);
    let mut out = Cables { mouth, ..Default::default() };
    match o.kind.as_str() {
        "winder" => {
            // Knochenform: oben und unten breit, dazwischen wird gewickelt; in jedem breiten Teil hält ein Schlitz ein Ende
            let (a, b) = (o.w / 2.0, o.h / 2.0);
            let side = (0.22 * o.w).max(o.cable + 2.0 * o.web);
            let end = (0.2 * o.h).max(1.5 * o.cable + 2.0 * o.web);
            // die Rundung endet vor dem Schlitz
            let q = (0.4 * side).min(0.7 * o.web).min((b - end) * 0.9).max(0.5);
            let mut cuts: Vec<Multi> = [-1.0, 1.0].iter().map(|s| area_of(round_rect((s * a).min(s * (a - side)) - if *s < 0.0 { 20.0 } else { 0.0 }, end - b, (s * a).max(s * (a - side)) + if *s > 0.0 { 20.0 } else { 0.0 }, b - end, q))).collect();
            let x = a - side / 2.0;
            for s in [1.0, -1.0] {
                cuts.extend(keyhole([s * x, s * (b - end + o.web + o.cable * 0.6)], o.cable, mouth, [0.0, -s], o.web + o.cable * 0.6 + 1.0));
            }
            let area = smooth(plate(area_of(round_rect(-a, -b, a, b, (0.35 * end).min(a * 0.5))), &cuts)?, r, o.tool);
            let m = (0.18 * end).max(1.5);
            loose(o, &area, [m + side - a, b - end + m, a - side - m, b - m], "cableWinder", &mut out);
        }
        "tag" => {
            let (a, b) = (o.w / 2.0, o.h / 2.0);
            let c = [-a + o.web + o.cable / 2.0, 0.0];
            let area = smooth(plate(area_of(round_rect(-a, -b, a, b, (0.3 * o.h).min(8.0))), &keyhole(c, o.cable, mouth, [-1.0, 0.0], o.web + o.cable))?, r, o.tool);
            let m = (0.15 * o.h).max(1.5);
            loose(o, &area, [c[0] + o.cable / 2.0 + o.web, m - b, a - 1.5 * m, b - m], "cableTag", &mut out);
        }
        _ => comb(o, r, &mut out)?,
    }
    Ok(out)
}
/// lose Teile, jedes mit eigenem Text, in Reihen auf dem Tisch
fn loose(o: &Opts, area: &Multi, text: [f64; 4], name: &'static str, out: &mut Cables) {
    let n = o.n.max(1);
    let cols = ((n as f64 * o.h / o.w).sqrt().ceil() as usize).clamp(1, n);
    let g = 8.0;
    for i in 0..n {
        let at = [(i % cols) as f64 * (o.w + g), -((i / cols) as f64) * (o.h + g), 0.0];
        out.pieces.push(Piece::new(name, area.clone(), vec![Place::flat(at)]));
        out.text.push((i, text));
    }
    out.size = [o.w, o.h, o.t];
}
fn comb(o: &Opts, r: f64, out: &mut Cables) -> Result<(), String> {
    let (t, d, n) = (o.t, o.cable, o.n.max(1));
    let p = d + o.web;
    // an der Wand: links und rechts Platz für eine Schraube
    let ear = if o.wall { 18.0 } else { 0.0 };
    let w = n as f64 * p + o.web + 2.0 * ear;
    let h = o.h.max(least_size(o)[1]);
    let c = h - (1.7 * d).max(0.5 * d + 4.0);
    let mut cuts: Vec<Multi> = (0..n).flat_map(|i| keyhole([ear + o.web + d / 2.0 + i as f64 * p, c], d, out.mouth, [0.0, 1.0], h - c + 5.0)).collect();
    if o.wall {
        cuts.extend([ear / 2.0, w - ear / 2.0].map(|x| area_of(circle([x, h / 2.0], 2.25))));
    }
    let body = smooth(plate(area_of(round_rect(0.0, 0.0, w, h, 3.0f64.min(0.3 * o.web + 1.0))), &cuts)?, r, o.tool);
    if o.wall {
        out.pieces.push(Piece::new("cableComb", body, vec![Place::front([0.0; 3])]));
        out.text.push((0, [ear, (0.12 * h).max(2.0), w - ear, c - d / 2.0 - (0.12 * h).max(2.0)]));
        out.size = [w, t, h];
        return Ok(());
    }
    // unten gerade, sonst steht der Kamm auf runden Ecken; Zapfen in den Sockel
    let at = tabs(w, 45.0, t);
    let mut add = tenons([0.0, 0.0], [w, 0.0], &at, t);
    add.push(rect(0.0, 0.0, w, 2.0 * t));
    let body = with_tenons(body, &add, o.tool)?;
    // Sockel: der Kamm steht hinten, davor ist Platz für einen Text
    let m = 6.0f64.max(t);
    let y = o.w - (1.8 * t).max(9.0);
    let base = plate(area_of(round_rect(-m, 0.0, w + m, o.w, (0.2 * o.w).min(8.0))), &mortises([0.0, y], false, &at, t, o.play, o.tool))?;
    out.pieces.push(Piece::new("cableBase", base, vec![Place::flat([0.0; 3])]));
    out.pieces.push(Piece::new("cableComb", body, vec![Place::front([0.0, y + t / 2.0, t])]));
    let q = (0.12 * o.w).max(3.0);
    out.text.push((0, [0.0, q, w, y - t / 2.0 - q]));
    out.size = [w + 2.0 * m, o.w, h + t];
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { kind: "comb".into(), n: 5, cable: 6.0, web: 8.0, snap: true, wall: false, w: 45.0, h: 35.0, t: 4.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_holder_can_be_cut() {
        for (kind, w, h) in [("comb", 45.0, 35.0), ("winder", 60.0, 90.0), ("tag", 60.0, 22.0)] {
            for (n, cable, web, t, tool, snap, wall) in [(5, 6.0, 8.0, 4.0, 0.0, true, false), (1, 4.0, 5.0, 3.0, 0.0, false, true), (12, 8.0, 7.0, 6.0, 3.0, true, false), (3, 7.0, 6.0, 3.0, 2.0, true, true)] {
                let o = Opts { kind: kind.into(), w, h, n, cable, web, t, tool, snap, wall, ..defaults() };
                let c = cables(&o).unwrap();
                let name = format!("{kind} {n} {cable} {wall}");
                assert_eq!(clash(&c.pieces, t, 0.03), None, "{name}");
                assert_eq!(c.pieces.len(), if kind != "comb" { n } else if wall { 1 } else { 2 }, "{name}");
                for p in &c.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 0.7 * t.min(web), "{name} {}: {th:?}", p.name);
                }
                for (i, q) in &c.text {
                    assert!(q[2] - q[0] > 4.0 && q[3] - q[1] > 4.0 && [[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&c.pieces[*i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
                }
            }
        }
    }
    /// mit den kleinsten Maßen geht noch alles, und ein Text hat Platz
    #[test]
    fn the_least_size_still_works() {
        for kind in KINDS {
            for (cable, web, t, tool) in [(3.0, 3.0, 3.0, 0.0), (6.0, 8.0, 4.0, 0.0), (12.0, 6.0, 9.0, 4.0)] {
                let o = Opts { kind: kind.into(), cable, web, t, tool, snap: false, ..defaults() };
                let [w, h] = least_size(&o);
                let c = cables(&Opts { w, h, ..o }).unwrap();
                assert_eq!(clash(&c.pieces, t, 0.03), None);
                assert!(c.pieces.iter().all(|p| p.area.len() == 1), "{kind} {cable}");
                assert!(c.text.iter().all(|(_, q)| q[2] - q[0] > 4.0 && q[3] - q[1] > 4.0), "{kind} {cable}: {:?}", c.text[0]);
            }
        }
    }
    /// das Kabel passt ins Loch, die Öffnung darüber ist enger; von Hand: 5 · 14 + 8 = 78 breit, Kamm 35 hoch auf 4 mm Sockel
    #[test]
    fn the_cable_snaps_in() {
        let c = cables(&defaults()).unwrap();
        assert_eq!((c.mouth, c.size), (4.5, [90.0, 45.0, 39.0]));
        let a = &c.pieces[1].area;
        assert!((span(a)[2] - 78.0).abs() < 0.01 && (span(a)[3] - 35.0).abs() < 0.01, "{:?}", span(a));
        let z = 35.0 - 10.2;
        let air = |x: f64, z: f64| !inside(a, x, z);
        assert!(air(11.0 - 2.9, z) && air(11.0 + 2.9, z) && !air(11.0 - 3.1, z));
        assert!(air(11.0, 32.0) && air(11.0 + 2.2, 31.0) && !air(11.0 + 2.4, 31.0));
        assert_eq!(cables(&Opts { snap: false, ..defaults() }).unwrap().mouth, 6.0);
    }
}
