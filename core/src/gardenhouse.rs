//! INSEKTENHOTEL, FUTTERHAUS, FLEDERMAUSKASTEN UND IGELHAUS für den Garten; die Halbhöhle steht in robinbox.rs.
//!
//! Die ersten beiden: zwei gleiche Giebelplatten, dazwischen Boden, Seiten und Fächer mit Zapfen an beiden
//! Enden. Das Dach hat im First genau 90 Grad: So stoßen die beiden Bretter mit geraden Kanten aneinander und sitzen auf Zapfen
//! der Giebel, kein schräger Schnitt nötig.
//! * Insektenhotel: offene Fächer zum Füllen, die Rückwand ist zu.
//! * Futterhaus: vorn und hinten offen, rundum ein niedriger Rand gegen das Wegwehen.
//! * Fledermauskasten: flacher Keil vor einer Rückwand mit Rillen, Einflug unten, eine Leiste dahinter zum Aufhängen.
//! * Igelhaus: ohne Boden, Eingang vorn, eine Zwischenwand mit dem Durchgang hinten, der Deckel liegt lose auf.
//!   Maße der beiden nach den Bauanleitungen des NABU (2023), der Aufbau mit Zapfen ist eigen.
//!
//! Lage: Breite = x, Tiefe = y (vorn 0), Höhe = z.
use crate::flatkit::{area_of, circle, cut, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;

pub const KINDS: [&str; 5] = ["insect", "feeder", "bats", "hedgehog", "robin"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Breite und Tiefe innen zwischen den Giebeln, Höhe bis zur Traufe
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub t: f64,
    pub play: f64,
    /// Dachüberstand vorn, hinten und an der Traufe
    pub eave: f64,
    /// Fächer (Insektenhotel) nebeneinander und übereinander
    pub cols: usize,
    pub rows: usize,
    /// Höhe des Randes (Futterhaus)
    pub rim: f64,
    /// Loch zum Aufhängen in der Rückwand (0 = ohne), Löcher im Boden für Regenwasser
    pub hang: f64,
    pub drain: bool,
    /// Einflugschlitz (Fledermauskasten), Weite des Eingangs (Igelhaus) oder freie Höhe über der Vorderwand (Halbhöhle)
    pub gate: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct House {
    pub pieces: Vec<Piece>,
    /// ganze Höhe, Größe eines Fachs (Breite, Höhe), Tiefe zum Füllen
    pub high: f64,
    pub cell: XY,
    /// Fächer sind zu klein für die Öffnungen
    pub tight: bool,
    /// Teil und Feld für den Namen; beim Insektenhotel und Futterhaus steht er auf dem Dach (Fenster)
    pub text: Option<(usize, [f64; 4])>,
}

pub fn house(o: &Opts) -> Result<House, String> {
    match o.kind.as_str() {
        "bats" => return bats(o),
        "hedgehog" => return hedgehog(o),
        "robin" => return crate::robinbox::robin(o),
        _ => {}
    }
    let feeder = o.kind == "feeder";
    let (w, d, h, t) = (o.w, o.d, o.h, o.t);
    let mid = w / 2.0;
    let slope = w / std::f64::consts::SQRT_2;
    let inset = 1.2 * t;
    let lip = (0.6 * t).max(5.0);
    let mut out = House { high: h + mid + t * std::f64::consts::SQRT_2, ..Default::default() };
    // --- was zwischen den Giebeln steckt: waagerecht (x0, x1, Unterkante) oder senkrecht (Außenkante links, z0, z1)
    let floor_z = inset;
    let mut flat: Vec<(&'static str, f64, f64, f64)> = vec![("houseFloor", inset, w - inset, floor_z)];
    let mut upright: Vec<(&'static str, f64, f64, f64)> = vec![];
    let mut open: Vec<Vec<XY>> = vec![];
    let z0 = floor_z + t;
    let (xi0, xi1) = (inset + t, w - inset - t);
    // Eine Öffnung lässt um das Fach einen Rand `lip` stehen; Ecken innen rund
    let r = (o.tool / 2.0 + 0.2).max(3.0);
    if feeder {
        let z1 = z0 + o.rim;
        upright.extend([("houseSide", inset, z0, z1), ("houseSide", w - inset - t, z0, z1)]);
        // Eingang: über dem Rand, oben halbrund bis ins Dach
        let (a, b, z) = (xi0 + lip, xi1 - lip, z1 + lip * 0.4);
        let rr = (b - a) / 2.0;
        // die Mitte des Bogens liegt so tief, dass er überall `2 t` vom Dach wegbleibt
        let zc = h.min(h + mid - (rr + 2.0 * t) * std::f64::consts::SQRT_2);
        let mut p = vec![[a, z], [b, z]];
        p.extend((0..=40).map(|i| std::f64::consts::PI * i as f64 / 40.0).map(|q| [mid + rr * q.cos(), zc.max(z + 1.0) + rr * q.sin()]));
        out.cell = [b - a, zc + rr - z];
        out.tight = b - a < 40.0 || zc < z + 10.0;
        open.push(soften(&p, r, 0.0));
    } else {
        // Seiten bis unter das Dach, ein Zwischenboden an der Traufe, darüber das Fach im Giebel
        upright.extend([("houseSide", inset, z0, h + inset - 0.5), ("houseSide", w - inset - t, z0, h + inset - 0.5)]);
        let (rows, cols) = (o.rows.max(1), o.cols.max(1));
        let top = h - t;
        let ch = (top - z0 - (rows - 1) as f64 * t) / rows as f64;
        let cw = (xi1 - xi0 - (cols - 1) as f64 * t) / cols as f64;
        out.cell = [cw, ch];
        out.tight = cw < 2.0 * lip + 15.0 || ch < 2.0 * lip + 15.0;
        for k in 0..rows {
            let z = z0 + k as f64 * (ch + t);
            flat.push(("houseShelf", xi0, xi1, z + ch));
            for i in 0..cols {
                let x = xi0 + i as f64 * (cw + t);
                if i > 0 {
                    upright.push(("houseDivider", x - t, z, z + ch));
                }
                if !out.tight {
                    open.push(round_rect(x + lip, z + lip, x + cw - lip, z + ch - lip, r));
                }
            }
        }
        // Dreieck im Giebel: überall 2 t vom Dach und `lip` über dem Zwischenboden
        let (z, e) = (h + lip, 2.0 * t * std::f64::consts::SQRT_2);
        let half = h + mid - e - z;
        if half > 18.0 {
            let half = half.min(mid - xi0 - lip * 0.5);
            open.push(soften(&[[mid - half, z], [mid + half, z], [mid, z + half]], r, 0.0));
        }
    }
    // --- Giebel mit Zapfen fürs Dach
    let body = area_of(vec![[0.0, 0.0], [w, 0.0], [w, h], [mid, h + mid], [0.0, h]]);
    let up = tabs(slope, 160.0, t);
    let mut tn = tenons([w, h], [mid, h + mid], &up, t);
    tn.extend(tenons([mid, h + mid], [0.0, h], &up, t));
    let body = with_tenons(body, &tn, o.tool)?;
    let mut slots: Vec<Multi> = vec![];
    let along = |l: f64| tabs(l, 130.0, t);
    for (_, a, b, z) in &flat {
        slots.extend(mortises([*a, z + t / 2.0], false, &along(b - a), t, o.play, o.tool));
    }
    for (_, x, a, b) in &upright {
        slots.extend(mortises([x + t / 2.0, *a], true, &along(b - a), t, o.play, o.tool));
    }
    let closed = plate(body, &slots)?;
    let windows: Vec<Multi> = open.into_iter().map(area_of).collect();
    let front = cut(closed.clone(), &windows)?;
    let back = if feeder {
        front.clone()
    } else {
        let r = (o.hang / 2.0).max(o.tool / 2.0);
        if o.hang > 0.0 { cut(closed, &[area_of(circle([mid, h + mid - 2.6 * t - r - 4.0], r))])? } else { closed }
    };
    if feeder {
        out.pieces.push(Piece::new("houseGable", front, vec![Place::front([0.0, t, 0.0]), Place::front([0.0, 2.0 * t + d, 0.0])]));
    } else {
        out.pieces.push(Piece::new("houseFront", front, vec![Place::front([0.0, t, 0.0])]));
        out.pieces.push(Piece::new("houseBack", back, vec![Place::front([0.0, 2.0 * t + d, 0.0])]));
    }
    // --- Böden und Wände, gleiche Teile zusammen
    let mut add = |p: Piece| match out.pieces.iter_mut().find(|q| q.name == p.name && q.area == p.area) {
        Some(q) => q.at.extend(p.at),
        None => out.pieces.push(p),
    };
    for (name, a, b, z) in &flat {
        let l = b - a;
        let at = along(l);
        let mut tn = tenons([0.0, 0.0], [l, 0.0], &at, t);
        tn.extend(tenons([l, d], [0.0, d], &at, t));
        let mut m = with_tenons(crate::flatkit::rect(0.0, 0.0, l, d), &tn, o.tool)?;
        if *name == "houseFloor" && o.drain {
            let r = 3.0_f64.max(o.tool / 2.0);
            let spots = [[0.18, 0.25], [0.82, 0.25], [0.5, 0.5], [0.18, 0.75], [0.82, 0.75]];
            m = cut(m, &spots.map(|q| area_of(circle([l * q[0], d * q[1]], r))))?;
        }
        add(Piece::new(name, m, vec![Place::flat([*a, t, *z])]));
    }
    for (name, x, a, b) in &upright {
        let l = b - a;
        let at = along(l);
        // Zapfen vorn (x = 0) und hinten (x = d)
        let mut tn = tenons([0.0, l], [0.0, 0.0], &at, t);
        tn.extend(tenons([d, 0.0], [d, l], &at, t));
        let m = with_tenons(crate::flatkit::rect(0.0, 0.0, d, l), &tn, o.tool)?;
        add(Piece::new(name, m, vec![Place::side([*x, t, *a])]));
    }
    // --- Dach: das linke Brett liegt am First über der Kante des rechten
    let len = d + 2.0 * t + 2.0 * o.eave;
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let roof = |extra: f64| -> Result<Multi, String> {
        // x entlang des Hauses, y vom First (0) nach unten
        let mut m = vec![];
        for y in [o.eave + t / 2.0, o.eave + 1.5 * t + d] {
            m.extend(mortises([y, 0.0], true, &up, t, o.play, o.tool));
        }
        plate(crate::flatkit::rect(0.0, -extra, len, slope + o.eave), &m)
    };
    // rechts: die Unterseite liegt auf der Schräge, nach außen zeigt (1, 0, 1); links gespiegelt
    out.pieces.push(Piece::new("houseRoofA", roof(0.0)?, vec![Place { o: [mid, d + 2.0 * t + o.eave, h + mid], u: [0.0, -1.0, 0.0], v: [k, 0.0, -k] }]));
    out.pieces.push(Piece::new("houseRoofB", roof(t)?, vec![Place { o: [mid, -o.eave, h + mid], u: [0.0, 1.0, 0.0], v: [-k, 0.0, -k] }]));
    Ok(out)
}

/// Fledermauskasten: `w` breit, die Rückwand `h` hoch, unten innen `d` tief und nach oben schmaler, unten bleibt `gate` offen
fn bats(o: &Opts) -> Result<House, String> {
    let (w, h, t, tool) = (o.w, o.h, o.t, o.tool);
    let inset = 1.2 * t;
    let (xi0, xi1) = (inset + t, w - inset - t);
    let (low, high) = (o.d, 0.4 * o.d);
    // Rückwand ab y = b, der Kasten sitzt oben, darunter bleibt eine Fläche zum Landen; das Dach fällt nach vorn um 15 Grad
    let (b, z0) = (o.d + 2.0 * t, 0.3 * h);
    let (sn, c) = 15f64.to_radians().sin_cos();
    let s = sn / c;
    let roof = |y: f64| h - s * (b - y);
    let (p0, p1) = ([b - low, z0], [b - high, roof(b - high)]);
    let long = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
    let e = [(p1[0] - p0[0]) / long, (p1[1] - p0[1]) / long];
    // die Leiste unter dem Einflug: vom schrägen Vorderbrett bis zum Schlitz, etwas über der Unterkante
    let z1 = z0 + inset;
    let y0 = b - low + (inset + t) * e[0] / e[1];
    let ledge = b - o.gate - y0;
    // das Vorderbrett endet oben dort, wo seine äußere Kante das Dach berührt
    let front = long - t * (e[0] + s * e[1]) / (e[1] - s * e[0]);
    if xi1 - xi0 < 40.0 || ledge < 8.0f64.max(0.8 * t) || front < 5.0 * t || o.gate < 5.0 {
        return Err("small".into());
    }
    let (up, fr) = (tabs(h - z0, 130.0, t), tabs(front, 130.0, t));
    let bar = [[0.3 * ledge, 0.7 * ledge]];
    // Seite: x nach hinten, y nach oben
    let side = {
        let mut tn = tenons([b, z0], [b, h], &up, t);
        tn.extend(tenons(p1, p0, &fr.iter().rev().map(|q| [long - q[1], long - q[0]]).collect::<Vec<_>>(), t));
        let m = with_tenons(area_of(vec![p0, [b, z0], [b, h], p1]), &tn, tool)?;
        plate(m, &mortises([y0, z1 + t / 2.0], false, &bar, t, o.play, tool))?
    };
    let at = [inset + t / 2.0, w - inset - t / 2.0];
    let slots = |a: &[XY], z: f64| -> Vec<Multi> { at.iter().flat_map(|x| mortises([*x, z], true, a, t, o.play, tool)).collect() };
    let mut back = Piece::new("houseBack", plate(round(0.0, 0.0, w, h), &slots(&up, z0))?, vec![Place::front([0.0, b + t, 0.0])]);
    // Rillen quer zum Festhalten, zwischen den Seiten
    let n = ((h - 20.0) / 10.0).floor().max(1.0) as usize;
    back.lines = (0..=n).map(|i| 10.0 + i as f64 * (h - 20.0) / n as f64).map(|z| ScoreLine { pts: vec![[xi0 + 4.0, z], [xi1 - 4.0, z]], closed: false }).collect();
    let wi = xi1 - xi0;
    let mut tn = tenons([wi, 0.0], [wi, ledge], &bar, t);
    tn.extend(tenons([0.0, ledge], [0.0, 0.0], &bar, t));
    let deep = (2.0 * t + low + o.eave) / c;
    let yr = b - low - t - o.eave;
    let (sw, over) = (40.0f64.max(2.2 * t), 70.0);
    let sl = h + 2.0 * over;
    let mut holes = vec![];
    if o.hang > 0.0 {
        let r = (o.hang / 2.0).max(tool / 2.0);
        holes.extend([22.0, sl - 22.0].map(|y| area_of(circle([sw / 2.0, y], r))));
    }
    let pieces = vec![
        Piece::new("houseFront", plate(round(0.0, 0.0, w, front), &slots(&fr, 0.0))?, vec![Place { o: [0.0, p0[0], z0], u: [1.0, 0.0, 0.0], v: [0.0, e[0], e[1]] }]),
        back,
        Piece::new("houseSide", side, vec![Place::side([inset, 0.0, 0.0]), Place::side([w - inset - t, 0.0, 0.0])]),
        Piece::new("houseLedge", with_tenons(crate::flatkit::rect(0.0, 0.0, wi, ledge), &tn, tool)?, vec![Place::flat([xi0, y0, z1])]),
        Piece::new("houseLid", round(0.0, 0.0, w + 2.0 * o.eave, deep), vec![Place { o: [-o.eave, yr, roof(yr)], u: [1.0, 0.0, 0.0], v: [0.0, c, sn] }]),
        Piece::new("houseStrip", plate(round(0.0, 0.0, sw, sl), &holes)?, vec![Place::front([(w - sw) / 2.0, b + 2.0 * t, -over])]),
    ];
    Ok(House { pieces, high: sl, cell: [wi, o.gate], tight: false, text: Some((0, [xi0 + 6.0, 0.35 * front, xi1 - 6.0, 0.7 * front])) })
}
/// Rechteck mit leicht gerundeten Ecken
fn round(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    area_of(round_rect(x0, y0, x1, y1, 4.0))
}
/// Igelhaus: `w` breit, innen `d` tief, vorn `h` hoch und nach hinten etwas niedriger, Eingang und Durchgang `gate` weit
fn hedgehog(o: &Opts) -> Result<House, String> {
    let (w, d, h, t, tool, g) = (o.w, o.d, o.h, o.t, o.tool, o.gate);
    let (inset, lip) = (1.2 * t, (0.6 * t).max(5.0));
    let (xi0, xi1) = (inset + t, w - inset - t);
    // rechts der Gang, links die Kammer
    let xd = xi1 - g - 2.0 * lip - t;
    let room = xd - xi0;
    let fall = 1.0 / 15.0;
    let (sn, c) = f64::atan(fall).sin_cos();
    let top = |y: f64| h - fall * y;
    let rear = top(2.0 * t + d);
    let leg = 2.0 * t;
    // Zwischenwand so viel niedriger, dass die Leisten unter dem Deckel darüber passen
    let down = t / c + 1.5;
    if room < 60.0 || d < g + leg + 3.0 * t || rear - down < g + 1.5 * t || g < 20.0 {
        return Err("small".into());
    }
    let r = (tool / 2.0 + 0.2).max(8.0);
    let gate = |x: f64| area_of(round_rect(x, -3.0 * r, x + g, g, r));
    let (up, low) = (tabs(rear, 130.0, t), tabs(rear - down, 130.0, t));
    // Wand längs: Zapfen vorn und hinten auf gleicher Höhe
    let wall = |at: &[XY], cutoff: f64| -> Result<Multi, String> {
        let (a, b) = (top(t) - cutoff, top(t + d) - cutoff);
        let mut tn = tenons([0.0, a], [0.0, 0.0], &at.iter().map(|q| [a - q[1], a - q[0]]).collect::<Vec<_>>(), t);
        tn.extend(tenons([d, 0.0], [d, b], at, t));
        with_tenons(area_of(vec![[0.0, 0.0], [d, 0.0], [d, b], [0.0, a]]), &tn, tool)
    };
    let mut slots: Vec<Multi> = vec![];
    for (x, at) in [(inset, &up), (xi1, &up), (xd, &low)] {
        slots.extend(mortises([x + t / 2.0, 0.0], true, at, t, o.play, tool));
    }
    let back = plate(area_of(vec![[0.0, 0.0], [w, 0.0], [w, rear], [0.0, rear]]), &slots)?;
    let gx = xd + t + lip;
    let front = plate(crate::flatkit::rect(0.0, 0.0, w, top(t)), &slots)?;
    let front = cut(front, &[gate(gx)])?;
    let divider = cut(wall(&low, down)?, &[gate(d - leg - g)])?;
    // Deckel mit zwei Leisten darunter, die ihn halten; er bleibt lose
    let slope = |y: f64| [y, top(y)];
    let lid = |x: f64, s: f64, under: f64| {
        let q = slope(0.0);
        Place { o: [x, q[0] + s * c - under * sn, q[1] - s * sn - under * c], u: [1.0, 0.0, 0.0], v: [0.0, c, -sn] }
    };
    let bar = (2.0 * t).clamp(12.0, 0.2 * d);
    let pieces = vec![
        Piece::new("houseFront", front, vec![Place::front([0.0, t, 0.0])]),
        Piece::new("houseBack", back, vec![Place::front([0.0, 2.0 * t + d, 0.0])]),
        Piece::new("houseSide", wall(&up, 0.0)?, vec![Place::side([inset, t, 0.0]), Place::side([xi1, t, 0.0])]),
        Piece::new("houseDivider", divider, vec![Place::side([xd, t, 0.0])]),
        Piece::new("houseLid", round(0.0, 0.0, w + 2.0 * o.eave, (d + 2.0 * t) / c + 2.0 * o.eave), vec![lid(-o.eave, -o.eave, 0.0)]),
        Piece::new("houseStrip", round(0.0, 0.0, xi1 - xi0 - 2.0, bar), vec![lid(xi0 + 1.0, (t + 1.0 + t * sn) / c, t), lid(xi0 + 1.0, (t + d - 1.0) / c - bar, t)]),
    ];
    let text = [xi0, 0.42 * h, xd, 0.78 * h];
    Ok(House { pieces, high: h + o.eave * fall + t / c, cell: [room, d], tight: false, text: Some((0, text)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;

    fn opts() -> Opts {
        Opts { kind: "insect".into(), gate: 0.0, w: 240.0, d: 100.0, h: 220.0, t: 10.0, play: 0.2, eave: 25.0, cols: 2, rows: 2, rim: 30.0, hang: 8.0, drain: true, tool: 0.0 }
    }
    #[test]
    fn houses_fit_together() {
        for kind in ["insect", "feeder"] {
            for (w, d, h, t, tool) in [(240.0, 100.0, 220.0, 10.0, 0.0), (320.0, 140.0, 300.0, 15.0, 6.0), (180.0, 80.0, 150.0, 6.0, 3.0), (400.0, 200.0, 260.0, 18.0, 8.0)] {
                for (cols, rows) in [(1, 1), (2, 2), (3, 2)] {
                    let o = Opts { kind: kind.into(), w, d, h, t, tool, cols, rows, ..opts() };
                    let b = house(&o).unwrap();
                    let name = format!("{kind} {w} {t} {cols}x{rows}");
                    if b.tight {
                        assert!(cols == 3, "{name}");
                        continue;
                    }
                    for p in &b.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > (0.4 * t).max(2.9), "{name} {} {th:?}", p.name);
                    }
                    assert_eq!(clash(&b.pieces, t, 0.03), None, "{name}");
                }
            }
        }
    }
    /// von Hand: 240 breit, Traufe 220, Dach 45 Grad: First bei 340, darauf die Bretter
    #[test]
    fn sizes_by_hand() {
        let b = house(&opts()).unwrap();
        assert!((b.high - (340.0 + 10.0 * std::f64::consts::SQRT_2)).abs() < 1e-9);
        let of = |n: &str| b.pieces.iter().find(|p| p.name == n).unwrap();
        // Brett: 100 + 2 · 10 + 2 · 25 = 170 lang; 240 / √2 = 169,71 + 25 breit, links 10 mehr
        let s = span(&of("houseRoofA").area);
        assert!((s[2] - 170.0).abs() < 1e-9 && (s[3] - s[1] - 194.706).abs() < 0.001, "{s:?}");
        let s = span(&of("houseRoofB").area);
        assert!((s[3] - s[1] - 204.706).abs() < 0.001);
        // 2 × 2 Fächer: ein Boden, zwei Zwischenböden, zwei Seiten, zwei Trenner
        assert_eq!((of("houseShelf").at.len(), of("houseSide").at.len(), of("houseDivider").at.len()), (2, 2, 2));
        // Fach: 240 − 2 · (12 + 10) − 10 = 186 / 2 = 93; hoch: 210 − 22 − 10 = 178 / 2 = 89
        assert!((b.cell[0] - 93.0).abs() < 1e-9 && (b.cell[1] - 89.0).abs() < 1e-9, "{:?}", b.cell);
    }
    fn nature(kind: &str) -> Opts {
        let o = Opts { kind: kind.into(), t: 18.0, ..opts() };
        if kind == "bats" { Opts { w: 280.0, d: 50.0, h: 400.0, eave: 20.0, gate: 20.0, hang: 6.0, ..o } } else { Opts { w: 450.0, d: 300.0, h: 260.0, eave: 40.0, gate: 100.0, ..o } }
    }
    #[test]
    fn boxes_for_animals_fit_together() {
        for kind in ["bats", "hedgehog"] {
            for (k, t, tool) in [(1.0, 18.0, 0.0), (1.0, 18.0, 6.0), (1.0, 10.0, 3.0), (1.3, 20.0, 8.0), (1.0, 12.0, 0.0)] {
                let n = nature(kind);
                let o = Opts { w: n.w * k, h: n.h * k, d: n.d * k, t, tool, ..n };
                let name = format!("{kind} {k} {t} {tool}");
                let b = house(&o).unwrap_or_else(|e| panic!("{name} {e}"));
                for p in &b.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > (0.35 * t).max(2.9), "{name} {} {th:?}", p.name);
                }
                assert_eq!(clash(&b.pieces, t, 0.03), None, "{name}");
            }
        }
        for o in [Opts { w: 100.0, ..nature("bats") }, Opts { gate: 45.0, ..nature("bats") }, Opts { w: 260.0, ..nature("hedgehog") }, Opts { h: 130.0, ..nature("hedgehog") }] {
            assert!(house(&o).is_err());
        }
    }
    /// von Hand: Kasten 280 breit, innen 280 − 4,4 · 18 = 200,8; Rückwand 400, Leiste 540. Igelhaus: Kammer 450 − 2 · 39,6 − 18 − 121,6 = 231,2
    #[test]
    fn animal_sizes_by_hand() {
        let b = house(&nature("bats")).unwrap();
        assert!((b.cell[0] - 200.8).abs() < 1e-9 && b.cell[1] == 20.0 && b.high == 540.0, "{:?}", b.cell);
        let of = |b: &House, n: &str| b.pieces.iter().find(|p| p.name == n).unwrap().clone();
        assert_eq!(span(&of(&b, "houseBack").area), [0.0, 0.0, 280.0, 400.0]);
        // zwischen der Leiste und der Rückwand bleibt der Einflug frei: 50 + 36 − 20
        let l = of(&b, "houseLedge");
        let y = l.at[0].o[1] + span(&l.area)[3];
        assert!((86.0 - y - 20.0).abs() < 1e-9, "{y}");
        let h = house(&nature("hedgehog")).unwrap();
        assert!((h.cell[0] - 231.2).abs() < 1e-9 && h.cell[1] == 300.0, "{:?}", h.cell);
        // der Eingang ist vorn rechts, der Durchgang hinten: beide 100 × 100
        for (n, x) in [("houseFront", 450.0 - 39.6 - 10.8 - 50.0), ("houseDivider", 300.0 - 36.0 - 50.0)] {
            let a = of(&h, n).area;
            for (q, free) in [([x - 49.0, 60.0], true), ([x + 49.0, 60.0], true), ([x, 99.0], true), ([x, 101.0], false), ([x - 51.0, 60.0], false), ([x + 51.0, 60.0], false)] {
                assert_eq!(!crate::kit::inside(&a, q[0], q[1]), free, "{n} {q:?}");
            }
        }
    }
}
