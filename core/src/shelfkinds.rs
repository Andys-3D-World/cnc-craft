//! WEITERE REGALE: Wandregal (Böden zwischen zwei Seiten, hinten Leisten für die Schrauben, vorn auf Wunsch eine Leiste, damit nichts
//! herunterfällt), Setzkasten aus gekreuzten Brettern und Eckregal mit viertelrunden Böden auf zwei Wandplatten.
//! Welt: x nach rechts, y nach hinten zur Wand, z nach oben.
use crate::flatkit::{area_of, circle, filleted, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;
use std::f64::consts::PI;

#[cfg(test)]
pub const KINDS: [&str; 3] = ["wall", "grid", "corner"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// außen; beim Eckregal ist `w` der Halbmesser der Böden und `d` bleibt frei
    pub w: f64,
    pub h: f64,
    pub d: f64,
    /// Böden, Fächer nebeneinander (Setzkasten)
    pub rows: usize,
    pub cols: usize,
    /// Leiste vorn, 0 = keine
    pub lip: f64,
    pub screw: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub size: V3,
    /// freie Höhe und Breite eines Fachs
    pub free: XY,
}

pub fn build(o: &Opts) -> Result<Made, String> {
    match o.kind.as_str() {
        "grid" => grid(o),
        "corner" => corner(o),
        _ => wall(o),
    }
}
fn screw(o: &Opts, c: XY) -> Multi {
    area_of(circle(c, (o.screw / 2.0).max(o.tool / 2.0)))
}
/// Zapfen am rechten Rand von (x, y0) nach oben, `at` ab y0
fn right(x: f64, y0: f64, len: f64, at: &[XY], t: f64) -> Vec<Multi> {
    tenons([x, y0], [x, y0 + len], at, t)
}
/// … am linken Rand; dieselben Stellen
fn left(x: f64, y0: f64, len: f64, at: &[XY], t: f64) -> Vec<Multi> {
    tenons([x, y0 + len], [x, y0], &at.iter().rev().map(|q| [len - q[1], len - q[0]]).collect::<Vec<_>>(), t)
}

fn wall(o: &Opts) -> Result<Made, String> {
    let (w, h, t, tool) = (o.w, o.h, o.t, o.tool);
    let n = o.rows.max(1);
    let e = (1.5 * t).max(6.0);
    // Seiten von y = 0 bis d − t, dahinter die Leisten an der Wand
    let deep = o.d - t;
    let lip = if o.lip > 0.0 { o.lip.max(2.0 * t) } else { 0.0 };
    let front = if lip > 0.0 { e } else { 0.0 };
    let rail = (0.18 * h / n as f64 + 5.0 * t).clamp(8.0 * t, 70.0f64.max(8.0 * t));
    // Unterkante jedes Bodens
    let top_free = (h * 0.12).max(e + rail);
    let pitch = if n > 1 { (h - e - top_free) / (n - 1) as f64 } else { 0.0 };
    let zs: Vec<f64> = (0..n).map(|i| e + i as f64 * pitch).collect();
    if (n > 1 && pitch < lip + 4.0 * t + 15.0) || deep < front + 6.0 * t || h < 2.0 * e + rail {
        return Err("small".into());
    }
    let across = tabs(deep - front - t.max(6.0), 90.0, t);
    let y0 = front + if lip > 0.0 { t.max(6.0) } else { t.max(6.0) / 2.0 };
    let across: Vec<XY> = across.iter().map(|q| [q[0].max(0.0), q[1].min(deep - y0 - 2.0)]).collect();
    // Leisten an der Wand hinter dem untersten und dem obersten Boden
    let backs: Vec<usize> = if n > 1 { vec![0, n - 1] } else { vec![0] };
    // die Seite steckt über dem Boden in der Leiste
    let hold = |z: f64| -> XY { [z + t + 0.35 * (rail - e - t), z + t + 0.35 * (rail - e - t) + (0.4 * (rail - e - t)).max(2.0 * t)] };

    // --- Seite (u = y nach hinten, v = z)
    let r = (0.3 * deep).min(40.0);
    let ring = filleted(&[([0.0, 0.0], r * 0.6), ([deep, 0.0], 0.0), ([deep, h], 0.0), ([0.0, h], r)]);
    let mut back_tabs: Vec<XY> = backs.iter().map(|i| hold(zs[*i])).collect();
    back_tabs.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut cuts: Vec<Multi> = zs.iter().flat_map(|z| mortises([y0, z + t / 2.0], false, &across, t, o.play, tool)).collect();
    let lt = tabs(lip, 60.0, t);
    if lip > 0.0 {
        cuts.extend(zs.iter().flat_map(|z| mortises([front + t / 2.0, z + t], true, &lt, t, o.play, tool)));
    }
    let side = plate(with_tenons(area_of(ring), &right(deep, 0.0, h, &back_tabs, t), tool)?, &cuts)?;

    // --- Boden zwischen den Seiten, bündig mit der Leiste vorn
    let long = w - 2.0 * t;
    let feet = tabs(long, 160.0, t);
    let body = |back: bool| -> Result<Multi, String> {
        let mut q = right(long, 0.0, deep - y0, &across, t);
        q.extend(left(0.0, 0.0, deep - y0, &across, t));
        if back {
            q.extend(tenons([long, deep - y0], [0.0, deep - y0], &feet.iter().rev().map(|q| [long - q[1], long - q[0]]).collect::<Vec<_>>(), t));
        }
        with_tenons(rect(0.0, front - y0, long, deep - y0), &q, tool)
    };
    let at = |i: usize| Place::flat([t, y0, zs[i]]);
    let mut out = Made { size: [w, o.d, h], free: [if n > 1 { pitch - t } else { h - e - t }, long], ..Default::default() };
    out.pieces.push(Piece::new("shfSide", side, vec![Place::side([0.0, 0.0, 0.0]), Place::side([w - t, 0.0, 0.0])]));
    out.pieces.push(Piece::new("shfBoard", body(true)?, backs.iter().map(|i| at(*i)).collect()));
    if n > 2 {
        out.pieces.push(Piece::new("shfBoard", body(false)?, (1..n - 1).map(at).collect()));
    }
    // --- Leiste an der Wand, reicht über beide Seiten
    let mut holes: Vec<Multi> = mortises([t, e + t / 2.0], false, &feet, t, o.play, tool);
    let g = hold(0.0);
    for x in [t / 2.0, w - t / 2.0] {
        holes.extend(mortises([x, e], true, &[g], t, o.play, tool));
    }
    // die Seite steht über den Rand hinaus: die Leiste ist je Seite etwas breiter
    let ear = e;
    if o.screw > 0.0 {
        let k = (w / 400.0).ceil().max(2.0) as usize;
        let sx = 2.0 * t + 3.0 * o.screw;
        holes.extend((0..k).map(|i| screw(o, [sx + (w - 2.0 * sx) * i as f64 / (k - 1) as f64, e + t + 0.5 * (rail - e - t)])));
    }
    let strip = plate(area_of(round_rect(-ear, 0.0, w + ear, rail, (0.2 * rail).min(8.0))), &holes)?;
    out.pieces.push(Piece::new("shfRail", strip, backs.iter().map(|i| Place::front([0.0, o.d, zs[*i] - e])).collect()));
    out.size[0] = w + 2.0 * ear;
    if lip > 0.0 {
        let mut q = right(long, 0.0, lip, &lt, t);
        q.extend(left(0.0, 0.0, lip, &lt, t));
        out.pieces.push(Piece::new("shfLip", with_tenons(rect(0.0, 0.0, long, lip), &q, tool)?, zs.iter().map(|z| Place::front([t, front + t, z + t])).collect()));
    }
    Ok(out)
}

fn grid(o: &Opts) -> Result<Made, String> {
    let (w, h, d, t, tool) = (o.w, o.h, o.d, o.t, o.tool);
    let (nx, nz) = (o.cols.max(1), o.rows.max(1));
    // die Seiten und die Bretter oben und unten stehen über: so bleibt neben den Schlitzen Holz
    let e = (1.5 * t).max(6.0);
    // Mitten der Bretter
    let xs: Vec<f64> = (0..=nx).map(|i| e + t / 2.0 + (w - 2.0 * e - t) * i as f64 / nx as f64).collect();
    let zs: Vec<f64> = (0..=nz).map(|i| e + t / 2.0 + (h - 2.0 * e - t) * i as f64 / nz as f64).collect();
    let free = [zs[1] - zs[0] - t, xs[1] - xs[0] - t];
    if free[0] < 3.0 * t.max(5.0) || free[1] < 3.0 * t.max(5.0) || d < 6.0 * t {
        return Err("small".into());
    }
    let s = t + o.play;
    // alle Bretter kreuzen sich mit halben Schlitzen: die senkrechten sind von vorn geschlitzt, die waagerechten von hinten
    let cross = |list: &[f64], long: f64, front: bool| -> Result<Multi, String> {
        let r = (0.6 * e).min(6.0);
        let cuts: Vec<Multi> = list
            .iter()
            .map(|c| {
                let (y0, y1) = if front { (-1.0, d / 2.0 + o.play / 2.0) } else { (d / 2.0 - o.play / 2.0, d + 1.0) };
                area_of(crate::flatkit::slot(c - s / 2.0, y0, c + s / 2.0, y1, tool, if front { [false, false, true, true] } else { [true, true, false, false] }))
            })
            .collect();
        plate(area_of(round_rect(0.0, 0.0, long, d, r)), &cuts)
    };
    let mut out = Made { size: [w, d, h], free, ..Default::default() };
    // waagerecht: u = x, v = y; senkrecht: u = z, v = y (Oberseite nach links)
    out.pieces.push(Piece::new("shfBoard", cross(&xs, w, true)?, zs.iter().map(|z| Place::flat([0.0, 0.0, z - t / 2.0])).collect()));
    out.pieces.push(Piece::new("shfSide", cross(&zs, h, false)?, xs.iter().map(|x| Place { o: [x + t / 2.0, 0.0, 0.0], u: [0.0, 0.0, 1.0], v: [0.0, 1.0, 0.0] }).collect()));
    Ok(out)
}

fn corner(o: &Opts) -> Result<Made, String> {
    let (r, h, t, tool) = (o.w, o.h, o.t, o.tool);
    let n = o.rows.max(1);
    let e = (1.5 * t).max(6.0);
    let pitch = if n > 1 { (h - 2.0 * e - t) / (n - 1) as f64 } else { 0.0 };
    if (n > 1 && pitch < 4.0 * t + 20.0) || h < 2.0 * e + 5.0 * t || r < 12.0 * t.max(5.0) {
        return Err("small".into());
    }
    let zs: Vec<f64> = if n > 1 { (0..n).map(|i| e + i as f64 * pitch).collect() } else { vec![h * 0.5 - t / 2.0] };
    // Ecke der Wände bei x = 0, y = 0 (die Wände laufen nach +x und nach −y; von vorn gesehen). Platte A steht an der Wand hinten
    // (y = −t … 0) von x = 0 an, Platte B an der Wand links (x = 0 … t) davor
    let wide = 0.62 * r;
    // Zapfen der Böden in A (Strecke ab x = t) und in B (Strecke ab y = −t nach vorn)
    let at = tabs(wide - t - e, 110.0, t);
    // Zapfen von B in A zwischen den Böden
    let mut join: Vec<XY> = vec![];
    if n > 1 {
        for z in &zs[..n - 1] {
            let m = z + t + (pitch - t) / 2.0;
            let l = (0.3 * (pitch - t)).clamp(2.0 * t, 60.0f64.max(2.0 * t));
            join.push([m - l / 2.0, m + l / 2.0]);
        }
    } else {
        let l = (0.12 * h).max(2.0 * t);
        join = vec![[0.22 * h - l / 2.0, 0.22 * h + l / 2.0], [0.78 * h - l / 2.0, 0.78 * h + l / 2.0]];
    }
    let round = 0.35 * wide;
    // die Nut für B liegt am Rand der Ecke: A steht dort um `e` über, das passt in die Ecke, weil B um `e` von ihr weg ist
    let ax = e + t / 2.0;
    let mut holes: Vec<Multi> = zs.iter().flat_map(|z| mortises([e + t, z + t / 2.0], false, &at, t, o.play, tool)).collect();
    holes.extend(mortises([ax, 0.0], true, &join, t, o.play, tool));
    let mut spots: Vec<XY> = vec![];
    if o.screw > 0.0 {
        let x = e + t + 0.55 * (wide - t);
        spots = if n > 1 { vec![[x, zs[0] + t + (pitch - t) / 2.0], [x, zs[n - 2] + t + (pitch - t) / 2.0]] } else { vec![[x, zs[0] + t + 0.25 * h], [x, zs[0] - 0.25 * h]] };
        if n == 2 {
            spots.truncate(1);
        }
    }
    let mut a_holes = holes;
    a_holes.extend(spots.iter().map(|c| screw(o, *c)));
    let a = plate(area_of(filleted(&[([0.0, 0.0], 3.0), ([e + wide, 0.0], round.min(0.4 * h)), ([e + wide, h], round.min(0.4 * h)), ([0.0, h], 3.0)])), &a_holes)?;
    // B: u = von der hinteren Platte nach vorn, v = z
    let mut b_holes: Vec<Multi> = zs.iter().flat_map(|z| mortises([0.0, z + t / 2.0], false, &at, t, o.play, tool)).collect();
    b_holes.extend(spots.iter().map(|c| screw(o, [c[0] - e - t, c[1]])));
    let ring = filleted(&[([0.0, 0.0], 0.0), ([wide - t, 0.0], round.min(0.4 * h)), ([wide - t, h], round.min(0.4 * h)), ([0.0, h], 0.0)]);
    let b = plate(with_tenons(area_of(ring), &left(0.0, 0.0, h, &join, t), tool)?, &b_holes)?;
    // Boden: Viertelkreis, u = x ab der linken Platte, v = nach hinten; Ecke hinten links bei (0, 0)
    let s = r - e - t;
    let arc = (0..=64).map(|i| PI / 2.0 * i as f64 / 64.0).map(|k| [s * k.sin(), -s * k.cos()]);
    let mut ring: Vec<XY> = vec![[0.0, 0.0]];
    ring.extend(arc);
    let mut q = tenons([s, 0.0], [0.0, 0.0], &at.iter().rev().map(|q| [s - q[1], s - q[0]]).collect::<Vec<_>>(), t);
    // nach links in B: von hinten nach vorn
    q.extend(tenons([0.0, 0.0], [0.0, -s], &at, t));
    let board = with_tenons(area_of(soften(&ring, 0.6, 0.0)), &q, tool)?;
    let x0 = e + t;
    Ok(Made {
        pieces: vec![
            Piece::new("shfWallA", a, vec![Place::front([0.0, 0.0, 0.0])]),
            // B steht mit der Oberseite nach rechts (zum Raum)
            Piece::new("shfWallB", crate::flatkit::mirrored(&b, wide - t), vec![Place::side([e, -wide, 0.0])]),
            Piece::new("shfCorner", board, zs.iter().map(|z| Place::flat([x0, -t, *z])).collect()),
        ],
        size: [r, r, h],
        free: [if n > 1 { pitch - t } else { 0.0 }, s],
    })
}
pub fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), w: 450.0, h: 420.0, d: 90.0, rows: 3, cols: 1, lip: 30.0, screw: 4.0, t: 6.0, play: 0.15, tool: 0.0 };
    match kind {
        "grid" => Opts { w: 500.0, h: 400.0, d: 80.0, rows: 3, cols: 4, lip: 0.0, ..o },
        "corner" => Opts { w: 220.0, h: 500.0, rows: 3, lip: 0.0, ..o },
        _ => o,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    #[test]
    fn every_shelf_goes_together() {
        for kind in KINDS {
            for (k, t, tool, rows, cols, lip) in [(1.0, 6.0, 0.0, 3, 4, 30.0), (0.7, 3.0, 0.0, 2, 3, 0.0), (1.8, 12.0, 6.0, 4, 2, 45.0), (1.5, 18.0, 6.0, 1, 1, 40.0), (2.0, 6.0, 3.0, 5, 6, 20.0)] {
                let p = preset(kind);
                let o = Opts { w: p.w * k, h: p.h * k, d: p.d * k, t, tool, rows, cols, lip, ..p };
                let name = format!("{kind} {k} {t} {rows}");
                let m = match build(&o) {
                    Ok(m) => m,
                    Err(e) => {
                        assert!(e == "small" && t > 15.0, "{name}: {e}");
                        continue;
                    }
                };
                assert_eq!(clash(&m.pieces, t, 0.03), None, "{name}");
                for p in &m.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 2.9, "{name} {}: {th:?}", p.name);
                }
                let boards: usize = m.pieces.iter().filter(|p| p.name == "shfBoard" || p.name == "shfCorner").map(|p| p.at.len()).sum();
                assert_eq!(boards, if kind == "grid" { rows + 1 } else { rows }, "{name}");
            }
        }
    }
    /// von Hand: Setzkasten 500 × 400 mit 4 × 3 Fächern aus 6 mm, 9 mm Überstand: (500 − 18 − 6) / 4 − 6 = 113 breit,
    /// (400 − 18 − 6) / 3 − 6 = 119,33 hoch; fünf Schlitze je waagerechtem Brett, vier je senkrechtem
    #[test]
    fn compartments_by_hand() {
        let m = grid(&preset("grid")).unwrap();
        assert!((m.free[1] - 113.0).abs() < 1e-9 && (m.free[0] - 119.3333).abs() < 1e-3, "{:?}", m.free);
        let [a, b] = [span(&m.pieces[0].area), span(&m.pieces[1].area)];
        assert!((a[2] - a[0] - 500.0).abs() < 1e-6 && (b[2] - b[0] - 400.0).abs() < 1e-6);
        assert_eq!((m.pieces[0].at.len(), m.pieces[1].at.len()), (4, 5));
    }
}
