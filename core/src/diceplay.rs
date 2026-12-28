//! WÜRFELTELLER und WÜRFELKÄSTCHEN aus Lagen. Teller: ein Boden und mehrere gleiche Ringe übereinander, ein Quersteg trennt ein Fach für
//! die Würfel ab. Kästchen: ein Block mit einer Mulde je Würfel eines Rollenspiel-Satzes, dazu ein Deckel, den zwei Magnete halten.
//! Alles liegt um (0, 0), z = 0 ist der Tisch.
use crate::flatkit::{area_of, circle, common, rect, round_rect, soften, XY};
use crate::kit::{plate, Piece, Place};
use crate::motifs::{bounds, gap};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const SHAPES: [&str; 5] = ["hexagon", "octagon", "round", "square", "shield"];
/// die sieben Würfel eines Satzes
pub const SET: [&str; 7] = ["20", "12", "10", "%", "8", "6", "4"];

#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    pub shape: String,
    /// größte Breite außen, Breite des Rands, Höhe des Rands über dem Boden
    pub size: f64,
    pub wall: f64,
    pub high: f64,
    /// Kante des größten Würfels; Fach für die Würfel
    pub dice: f64,
    pub shelf: bool,
    pub t: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub pieces: Vec<Piece>,
    pub size: [f64; 3],
    /// Teil und Feld für Text
    pub text: Option<(usize, [f64; 4])>,
    /// Beschriftung je Mulde: Teil, Feld, Text
    pub names: Vec<(usize, [f64; 4], &'static str)>,
    /// Lagen des Rands (Teller) oder des Blocks (Kästchen)
    pub layers: usize,
    /// freie Fläche zum Würfeln: Breite und Tiefe
    pub free: XY,
}

fn outline(shape: &str, s: f64) -> Vec<XY> {
    let poly = |n: usize, a0: f64| (0..n).map(|k| (a0 + 2.0 * PI * k as f64 / n as f64).sin_cos()).map(|(q, c)| [c * s / 2.0, q * s / 2.0]).collect::<Vec<XY>>();
    match shape {
        "octagon" => soften(&poly(8, PI / 8.0), 4.0, 0.0),
        "round" => circle([0.0; 2], s / 2.0),
        "square" => round_rect(-s / 2.0, -s / 2.0, s / 2.0, s / 2.0, 0.08 * s),
        "shield" => crate::contours::contour("shield", s).unwrap_or_default(),
        _ => soften(&poly(6, 0.0), 4.0, 0.0),
    }
}
fn shrunk(p: &[XY], d: f64, r: f64) -> Option<Vec<XY>> {
    let q = crate::polyoffset::offset_polygon(p, -d, 0.01).into_iter().max_by(|a, b| crate::polyoffset::polygon_area(a).abs().total_cmp(&crate::polyoffset::polygon_area(b).abs()))?;
    Some(soften(&q, r.max(1.0), 0.0))
}

pub fn tray(o: &Tray) -> Result<Made, String> {
    let ring = outline(&o.shape, o.size);
    let inner = shrunk(&ring, o.wall, o.tool / 2.0).ok_or("small")?;
    let b = bounds(&inner);
    let n = (o.high / o.t - 1e-6).ceil().max(1.0) as usize;
    let hole = area_of(inner.clone());
    let mut open = vec![hole.clone()];
    let mut out = Made { layers: n, ..Default::default() };
    // Quersteg: das Fach hinten ist so tief, dass zwei Finger an den Würfel kommen
    let bar = o.wall.min(10.0).max(2.0 * o.t).max(6.0);
    let deep = (1.35 * o.dice).max(16.0);
    let mut y1 = b[3];
    if o.shelf {
        // hinten wird die Form schmaler: das Fach beginnt dort, wo drei Würfel nebeneinander passen
        let wide = |y: f64| { let xs: Vec<f64> = crossings(&inner, y); if xs.len() < 2 { 0.0 } else { xs[xs.len() - 1] - xs[0] } };
        let mut top = b[3];
        while top > b[1] && wide(top) < 3.4 * o.dice {
            top -= 0.5;
        }
        y1 = top - deep - bar;
        if y1 - b[1] < 3.0 * o.dice {
            return Err("small".into());
        }
        let r = (o.tool / 2.0).max(2.0);
        let part = |m: Multi| -> Multi { m.into_iter().map(|p| p.into_iter().map(|q| crate::flatkit::closed(soften(&q[..q.len() - 1], r, 0.0))).collect()).collect() };
        open = vec![part(common(hole.clone(), rect(b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, y1))?), part(common(hole, rect(b[0] - 1.0, y1 + bar, b[2] + 1.0, b[3] + 1.0))?)];
    }
    if y1 - b[1] < 3.0 * o.dice || b[2] - b[0] < 4.0 * o.dice {
        return Err("small".into());
    }
    out.free = [b[2] - b[0], y1 - b[1]];
    out.size = [bounds(&ring)[2] - bounds(&ring)[0], bounds(&ring)[3] - bounds(&ring)[1], (n + 1) as f64 * o.t];
    // Text in der Mitte der Würfelfläche
    let field: Vec<XY> = open[0][0][0].clone();
    out.text = crate::contours::field(&field[..field.len() - 1], 2.4, 0.09 * o.size).map(|f| (0, f));
    let ring = area_of(ring);
    out.pieces.push(Piece::new("dtrBase", ring.clone(), vec![Place::flat([0.0; 3])]));
    out.pieces.push(Piece::new("dtrRing", plate(ring, &open)?, (1..=n).map(|k| Place::flat([0.0, 0.0, k as f64 * o.t])).collect()));
    Ok(out)
}
/// wo der Ring die Höhe y kreuzt, von links nach rechts
fn crossings(r: &[XY], y: f64) -> Vec<f64> {
    let n = r.len();
    let mut out: Vec<f64> = (0..n).map(|i| (r[i], r[(i + 1) % n])).filter(|(a, b)| (a[1] > y) != (b[1] > y)).map(|(a, b)| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1])).collect();
    out.sort_by(f64::total_cmp);
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vault {
    /// Umriss: "hexagon", "octagon", "round" – oder "row" für einen flachen Riegel mit allen Würfeln nebeneinander
    pub shape: String,
    /// größte Breite des W20 (Fläche zu Fläche)
    pub dice: f64,
    /// Magnete: Ø, 0 = ohne
    pub magnet: f64,
    pub t: f64,
    pub tool: f64,
}
pub const VAULTS: [&str; 4] = ["hexagon", "octagon", "round", "row"];

pub fn vault(o: &Vault) -> Result<Made, String> {
    // Mulde: Sechseck, in das ein Würfel mit Luft passt; darum herum bleibt Holz
    let hole = 1.22 * o.dice;
    let web = (1.2 * o.t).clamp(4.0, 8.0);
    let pitch = hole + web;
    let six = |c: XY, w: f64| -> Vec<XY> {
        let r = w / 2.0 / (PI / 6.0).cos();
        let p: Vec<XY> = (0..6).map(|k| (PI / 6.0 + k as f64 * PI / 3.0).sin_cos()).map(|(s, q)| [c[0] + r * q, c[1] + r * s]).collect();
        soften(&p, (o.tool / 2.0).max(1.0), 0.0)
    };
    let mags = if o.magnet > 0.0 { o.magnet.max(o.tool) / 2.0 + 0.05 } else { 0.0 };
    // Platz für die Magnete zwischen Mulde und Rand
    let rim = (web + 2.0).max(6.0);
    let (at, ring, spots): (Vec<XY>, Vec<XY>, Vec<XY>) = if o.shape == "row" {
        let at: Vec<XY> = (0..7).map(|i| [(i as f64 - 3.0) * pitch, 0.0]).collect();
        let ear = if mags > 0.0 { 2.0 * mags + 6.0 } else { 0.0 };
        let (x, y) = (3.0 * pitch + hole / 2.0 + rim + ear, hole / 2.0 / (PI / 6.0).cos() + rim);
        (at, round_rect(-x, -y, x, y, 8.0), vec![[-x + rim + mags, 0.0], [x - rim - mags, 0.0]])
    } else {
        // einer in der Mitte, sechs darum: Spitzen der Mulden oben und unten, Nachbarn bei 0°, 60° …
        let mut at = vec![[0.0, 0.0]];
        at.extend((0..6).map(|k| (k as f64 * PI / 3.0).sin_cos()).map(|(s, c)| [pitch * c, pitch * s]));
        let far = pitch + hole / 2.0 / (PI / 6.0).cos() + rim;
        let ring = match o.shape.as_str() {
            "round" => circle([0.0; 2], far),
            "octagon" => soften(&(0..8).map(|k| (PI / 8.0 + k as f64 * PI / 4.0).sin_cos()).map(|(s, c)| [c * far / (PI / 8.0).cos(), s * far / (PI / 8.0).cos()]).collect::<Vec<XY>>(), 5.0, 0.0),
            // Sechseck mit den Ecken bei 0°, 60° …: dort liegen die äußeren Mulden
            _ => soften(&(0..6).map(|k| (k as f64 * PI / 3.0).sin_cos()).map(|(s, c)| [c, s]).map(|q| { let f = (far + 0.15 * pitch) / 1.0; [q[0] * f, q[1] * f] }).collect::<Vec<XY>>(), 8.0, 0.0),
        };
        (at, ring, vec![])
    };
    // Magnete dort, wo zwischen den Mulden und dem Rand am meisten Holz ist: zwei Stellen gegenüber
    let holes: Vec<Vec<XY>> = at.iter().map(|c| six(*c, hole)).collect();
    let free = |q: XY| holes.iter().map(|h| -gap(h, q)).fold(gap(&ring, q), f64::min);
    let spots = if mags <= 0.0 {
        vec![]
    } else if !spots.is_empty() {
        spots
    } else {
        let best = (0..60).flat_map(|i| (0..60).map(move |j| (i, j))).map(|(i, j)| (PI / 60.0 * i as f64, 0.4 * pitch + 1.2 * pitch * j as f64 / 60.0)).map(|(a, r)| [r * a.cos(), r * a.sin()]).max_by(|a, b| free(*a).min(free([-a[0], -a[1]])).total_cmp(&free(*b).min(free([-b[0], -b[1]])))).unwrap_or([0.0; 2]);
        vec![best, [-best[0], -best[1]]]
    };
    if spots.iter().any(|q| free(*q) < mags + 2.0) {
        return Err("magnet".into());
    }
    let n = ((1.08 * o.dice) / o.t - 1e-6).ceil().max(1.0) as usize;
    let b = bounds(&ring);
    let body = area_of(ring);
    let bores: Vec<Multi> = spots.iter().map(|q| area_of(circle(*q, mags))).collect();
    let cups: Vec<Multi> = holes.iter().map(|h| area_of(h.clone())).collect();
    let mut top = cups.clone();
    top.extend(bores.clone());
    let mut out = Made { layers: n, size: [b[2] - b[0], b[3] - b[1], (n + 3) as f64 * o.t], ..Default::default() };
    let flat = |z: usize| Place::flat([0.0, 0.0, z as f64 * o.t]);
    let magnets = !bores.is_empty();
    out.pieces.push(Piece::new("vltBase", body.clone(), vec![flat(0)]));
    if magnets {
        if n > 1 {
            out.pieces.push(Piece::new("vltCups", plate(body.clone(), &cups)?, (1..n).map(flat).collect()));
        }
        out.pieces.push(Piece::new("vltTop", plate(body.clone(), &top)?, vec![flat(n)]));
        out.pieces.push(Piece::new("vltLidIn", plate(body.clone(), &bores)?, vec![flat(n + 1)]));
        out.pieces.push(Piece::new("vltLid", body, vec![flat(n + 2)]));
    } else {
        // ohne Magnete liegt der Deckel nur auf, ein Gummiband hält ihn
        out.pieces.push(Piece::new("vltCups", plate(body.clone(), &cups)?, (1..=n).map(flat).collect()));
        out.pieces.push(Piece::new("vltLid", body, vec![flat(n + 1)]));
        out.size[2] = (n + 2) as f64 * o.t;
    }
    // Name jedes Würfels am Boden seiner Mulde
    let s = 0.22 * hole;
    out.names = at.iter().zip(SET).map(|(c, w)| (0, [c[0] - 1.4 * s, c[1] - s, c[0] + 1.4 * s, c[1] + s], w)).collect();
    let lid = out.pieces.len() - 1;
    out.text = Some((lid, if o.shape == "row" { [b[0] * 0.8, -0.3 * hole, b[2] * 0.8, 0.3 * hole] } else { [-1.05 * pitch, -0.34 * pitch, 1.05 * pitch, 0.34 * pitch] }));
    Ok(out)
}
pub fn tray_preset() -> Tray {
    Tray { shape: "hexagon".into(), size: 240.0, wall: 14.0, high: 24.0, dice: 16.0, shelf: true, t: 6.0, tool: 0.0 }
}
pub fn vault_preset() -> Vault {
    Vault { shape: "hexagon".into(), dice: 21.0, magnet: 6.0, t: 6.0, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn check(name: &str, m: &Made, t: f64) {
        assert_eq!(clash(&m.pieces, t, 0.03), None, "{name}");
        for p in &m.pieces {
            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
            let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
            assert!(th.0 > 1.9, "{name} {}: {th:?}", p.name);
        }
        let (i, b) = m.text.unwrap_or_else(|| panic!("{name}: no text"));
        assert!(b[2] - b[0] > 20.0 && [[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&m.pieces[i].area, b[k[0]], b[k[1]])), "{name}: {b:?}");
    }
    #[test]
    fn every_tray_goes_together() {
        for shape in SHAPES {
            for (size, wall, high, dice, shelf, t, tool) in [(240.0, 14.0, 24.0, 16.0, true, 6.0, 0.0), (180.0, 10.0, 20.0, 16.0, false, 4.0, 0.0), (400.0, 25.0, 30.0, 25.0, true, 12.0, 6.0)] {
                let o = Tray { shape: shape.into(), size, wall, high, dice, shelf, t, tool };
                let name = format!("{shape} {size}");
                let m = tray(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                check(&name, &m, t);
                assert_eq!(m.layers, (high / t).ceil() as usize);
                assert_eq!(m.pieces[1].area[0].len(), if shelf { 3 } else { 2 }, "{name}");
                // zum Würfeln bleiben mindestens drei Würfel Platz
                assert!(m.free[1] >= 3.0 * dice, "{name} {:?}", m.free);
            }
        }
        assert!(tray(&Tray { size: 90.0, ..tray_preset() }).is_err());
    }
    #[test]
    fn every_vault_goes_together() {
        for shape in VAULTS {
            for (dice, magnet, t, tool) in [(21.0, 6.0, 6.0, 0.0), (21.0, 0.0, 4.0, 0.0), (28.0, 8.0, 10.0, 3.0), (18.0, 5.0, 5.0, 2.0)] {
                let name = format!("{shape} {dice} {magnet}");
                let m = vault(&Vault { shape: shape.into(), dice, magnet, t, tool }).unwrap_or_else(|e| panic!("{name}: {e}"));
                check(&name, &m, t);
                // tief genug für den größten Würfel, und ein Kreis mit seinem Ø passt in jede Mulde
                assert!(m.layers as f64 * t >= dice, "{name}");
                let cups = &m.pieces.iter().find(|p| p.name == "vltCups").unwrap().area[0];
                assert_eq!(cups.len(), 8, "{name}");
                for h in &cups[1..] {
                    assert!(crate::motifs::widest(&h[..h.len() - 1]).1 > 0.55 * dice, "{name}");
                }
                assert_eq!(m.names.len(), 7);
            }
        }
    }
}
