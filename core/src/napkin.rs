//! SERVIETTENHALTER: stehend (zwei Platten auf einem Boden, dazwischen stehen die Servietten auf Rippen) oder liegend (flacher Kasten
//! mit offenen Seiten und einem Gewicht obendrauf). „caddy": hinten die Servietten, vorn Fächer für Besteck, dazwischen eine hohe Platte
//! mit Griff.
use crate::flatkit::{area_of, circle, round_rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{gap, panel, put, scatter};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["stand", "flat", "caddy"];
/// Motive: ein großes, viele kleine, keine
pub const LOOKS: [&str; 3] = ["one", "many", "none"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Kante der gefalteten Serviette
    pub size: f64,
    /// so dick ist der Stapel
    pub stack: f64,
    /// stehend: Breite und Höhe der Platten, Form oben
    pub w: f64,
    pub h: f64,
    pub top: String,
    pub look: String,
    /// Größe der kleinen Motive
    pub small: f64,
    /// Höhe des Streifens für Text, 0 = keiner
    pub strip: f64,
    /// liegend: Gewicht aus zwei Lagen
    pub weight: bool,
    /// Besteckträger: Fächer nebeneinander und ihre Tiefe
    pub cells: usize,
    pub cell: f64,
    pub tiles: Vec<Vec<XY>>,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Holder {
    pub pieces: Vec<Piece>,
    /// Teile und Feld für den Text
    pub text: Option<(usize, [f64; 4])>,
    pub size: [f64; 3],
    /// Größe des großen Motivs oder Zahl der kleinen, 0 = kein Platz
    pub motif: f64,
}

/// Rand außen neben den Platten auf dem Boden
fn edge(t: f64) -> f64 {
    (2.0 * t).max(10.0)
}
/// Höhe der Rippen, auf denen die Servietten stehen
fn rise(t: f64) -> f64 {
    (3.5 * t).max(16.0)
}

/// Motiv als Öffnung: Platz für den Fräser in den Ecken, und Spitzen aus Holz (Kerbe im Herz) werden etwas rund
fn opening(o: &Opts, q: Vec<XY>) -> Multi {
    area_of(tidy(soften(&q, o.tool / 2.0, 0.6)))
}
/// Mitte (x = 0) und Halbmesser des größten Kreises über der Höhe `low`
fn best(ring: &[XY], low: f64, margin: f64) -> (XY, f64) {
    let top = ring.iter().map(|q| q[1]).fold(0.0, f64::max);
    (0..=200).map(|i| [0.0, low + (top - low) * i as f64 / 200.0]).map(|c| (c, (gap(ring, c) - margin).min(c[1] - low))).fold(([0.0, 0.0], 0.0), |b, q| if q.1 > b.1 + 1e-9 { q } else { b })
}
/// Motive in einer Platte über der Höhe `low`; zurück die Löcher und wie groß oder wie viele
fn decor(o: &Opts, ring: &[XY], low: f64) -> (Vec<Multi>, f64) {
    let margin = (2.0 * o.t).max(8.0);
    let soft = |q: Vec<XY>| opening(o, q);
    if o.tiles.is_empty() || o.look == "none" {
        return (vec![], 0.0);
    }
    let (c, r) = best(ring, low, margin);
    if o.look == "one" {
        // von der Mitte bis zur äußersten Spitze eines Motivs ist es etwas mehr als sein halbes Maß
        let far = o.tiles[0].iter().map(|q| q[0].hypot(q[1])).fold(0.5, f64::max);
        let d = r / far;
        return if d >= 15.0 { (vec![soft(put(&o.tiles[0], c, d, 0.0))], d) } else { (vec![], 0.0) };
    }
    let web = (1.2 * o.t).max(4.0);
    let far = o.tiles.iter().flatten().map(|q| q[0].hypot(q[1])).fold(0.5, f64::max);
    let list: Vec<Vec<XY>> = scatter(ring, c[1], margin, 2.0 * far * o.small, web, &o.tiles, &[]).into_iter().filter(|m| m.iter().all(|q| q[1] > low)).collect();
    // `scatter` rechnet mit Ø 1: Motive wieder auf ihr eigenes Maß bringen
    let list: Vec<Vec<XY>> = list.into_iter().map(|m| {
        let c = m.iter().fold([0.0, 0.0], |a, q| [a[0] + q[0] / m.len() as f64, a[1] + q[1] / m.len() as f64]);
        m.iter().map(|q| [c[0] + (q[0] - c[0]) / (2.0 * far), c[1] + (q[1] - c[1]) / (2.0 * far)]).collect()
    }).collect();
    let n = list.len() as f64;
    (list.into_iter().map(soft).collect(), n)
}

pub fn holder(o: &Opts) -> Result<Holder, String> {
    match o.kind.as_str() {
        "stand" => stand(o),
        "caddy" => caddy(o),
        _ => flat(o),
    }
}
/// Träger: Boden, vorn eine niedrige, hinten eine höhere und in der Mitte die Platte mit dem Griff; dazwischen Querwände
fn caddy(o: &Opts) -> Result<Holder, String> {
    let (w, h, t, tool, n) = (o.w, o.h, o.t, o.tool, o.cells.max(1));
    let e = edge(t);
    let hf = 0.78 * h;
    // Querwände vorn: bei x = m die äußeren, dazwischen gleich breite Fächer. Hinten sitzen sie etwas weiter innen
    let m = (1.6 * t).max(7.0);
    let room = (w - 2.0 * m - t) / n as f64;
    let grip = [(0.55 * w).clamp(75.0, 120.0), 26.0];
    let top = h + grip[1] + 2.0 * (2.0 * t).max(12.0);
    if room < 2.5 * t + 12.0 || hf < 35.0 || o.cell < 4.0 * t || w < grip[0] + 50.0 || o.strip > 0.3 * hf {
        return Err("small".into());
    }
    let xs: Vec<f64> = (0..=n).map(|i| -w / 2.0 + m + t / 2.0 + i as f64 * room).collect();
    let back = [-w / 2.0 + m + 2.6 * t, w / 2.0 - m - 2.6 * t];
    let hc = hf - 6.0;
    let hb = 0.6 * h;
    let (foot, sf, sb) = (tabs(w, 60.0, t), tabs(hc, 200.0, t), tabs(hb, 200.0, t));
    let (uf, ub) = (tabs(o.cell, 60.0, t), tabs(o.stack, 60.0, t));
    let slots = |xs: &[f64], at: &[XY]| xs.iter().flat_map(|x| mortises([*x, 0.0], true, at, t, o.play, tool)).collect::<Vec<Multi>>();
    let stands = |ring: Vec<XY>, holes: &[Multi]| plate(with_tenons(area_of(ring), &tenons([-w / 2.0, 0.0], [w / 2.0, 0.0], &foot, t), tool)?, holes);
    // unten eckig, oben rund
    let sheet = |h: f64| -> Vec<XY> { [vec![[-w / 2.0, 0.0], [w / 2.0, 0.0]], round_rect(-w / 2.0, h - 40.0, w / 2.0, h, 8.0).into_iter().filter(|q| q[1] > h - 20.0).collect()].concat() };
    let front = stands(sheet(hf), &slots(&xs, &sf))?;
    let rear = stands(sheet(h), &slots(&back, &sb))?;
    let mid = {
        let g = grip[0] / 2.0 + (2.5 * t).max(16.0);
        let ring = vec![[-w / 2.0, -20.0], [w / 2.0, -20.0], [w / 2.0, h], [g + 8.0, h + 6.0], [g, top], [-g, top], [-g - 8.0, h + 6.0], [-w / 2.0, h]];
        let ring = crate::flatkit::common(area_of(tidy(soften(&ring, 10.0, 12.0))), crate::flatkit::rect(-w, 0.0, w, top + 1.0))?;
        let mut holes = slots(&xs, &sf);
        holes.extend(slots(&back, &sb));
        let y = top - (2.0 * t).max(12.0) - grip[1];
        holes.push(area_of(round_rect(-grip[0] / 2.0, y, grip[0] / 2.0, y + grip[1], 0.49 * grip[1])));
        plate(with_tenons(ring, &tenons([-w / 2.0, 0.0], [w / 2.0, 0.0], &foot, t), tool)?, &holes)?
    };
    let cross = |d: f64, h: f64, under: &[XY], side: &[XY]| -> Result<Multi, String> {
        let mut q = tenons([0.0, 0.0], [d, 0.0], under, t);
        q.extend(tenons([d, 0.0], [d, h], side, t));
        q.extend(tenons([0.0, h], [0.0, 0.0], side, t));
        with_tenons(crate::flatkit::rect(0.0, 0.0, d, h), &q, tool)
    };
    let ys = [e, e + t + o.cell, e + 2.0 * t + o.cell + o.stack];
    let deep = ys[2] + t + e;
    let mut cuts: Vec<Multi> = ys.iter().flat_map(|y| mortises([-w / 2.0, y + t / 2.0], false, &foot, t, o.play, tool)).collect();
    cuts.extend(xs.iter().flat_map(|x| mortises([*x, ys[0] + t], true, &uf, t, o.play, tool)));
    cuts.extend(back.iter().flat_map(|x| mortises([*x, ys[1] + t], true, &ub, t, o.play, tool)));
    let base = plate(area_of(round_rect(-w / 2.0 - 8.0, 0.0, w / 2.0 + 8.0, deep, 8.0)), &cuts)?;
    let pieces = vec![
        Piece::new("napkinBase", base, vec![Place::flat([0.0; 3])]),
        Piece::new("napkinFront", front, vec![Place::front([0.0, ys[0] + t, t])]),
        Piece::new("napkinGrip", mid, vec![Place::front([0.0, ys[1] + t, t])]),
        Piece::new("napkinBack", rear, vec![Place::front([0.0, ys[2] + t, t])]),
        Piece::new("napkinCell", cross(o.cell, hc, &uf, &sf)?, xs.iter().map(|x| Place::side([x - t / 2.0, ys[0] + t, t])).collect()),
        Piece::new("napkinSide", cross(o.stack, hb, &ub, &sb)?, back.iter().map(|x| Place::side([x - t / 2.0, ys[1] + t, t])).collect()),
    ];
    // Text über den Zapfen der Querwände
    let text = (o.strip > 0.0).then(|| (1, [-w / 2.0 + 10.0, (hf - 6.0 - o.strip).max(sf[0][1] + 2.0), w / 2.0 - 10.0, hf - 5.0]));
    Ok(Holder { pieces, text, size: [w + 16.0, deep, top + t], motif: 0.0 })
}

fn stand(o: &Opts) -> Result<Holder, String> {
    let (w, h, t, tool) = (o.w, o.h, o.t, o.tool);
    let (e, up) = (edge(t), rise(t));
    let n = if w > 220.0 { 3 } else { 2 };
    let xs: Vec<f64> = (0..n).map(|i| w * ((i as f64 + 0.5) / n as f64 - 0.5)).collect();
    let deep = o.stack + 2.0 * (t + e);
    let foot = tabs(w, 60.0, t);
    let (side, under) = (tabs(up, 200.0, t), tabs(o.stack, 60.0, t));
    // zwischen den Schlitzen im Boden muss etwas stehen bleiben
    if under[0][0] < 3.0 || h < up + o.strip + 30.0 {
        return Err("small".into());
    }
    let ring = panel(&o.top, w, h);
    let mut holes: Vec<Multi> = xs.iter().flat_map(|x| mortises([*x, 0.0], true, &side, t, o.play, tool)).collect();
    let low = up + if o.strip > 0.0 { o.strip + 6.0 } else { 2.0 };
    let (cuts, motif) = decor(o, &ring, low);
    holes.extend(cuts);
    let wall = plate(with_tenons(area_of(ring), &tenons([-w / 2.0, 0.0], [w / 2.0, 0.0], &foot, t), tool)?, &holes)?;
    let rib = {
        let s = o.stack;
        let mut q = tenons([0.0, 0.0], [s, 0.0], &under, t);
        q.extend(tenons([s, 0.0], [s, up], &side, t));
        q.extend(tenons([0.0, up], [0.0, 0.0], &side, t));
        with_tenons(area_of(vec![[0.0, 0.0], [s, 0.0], [s, up], [0.0, up]]), &q, tool)?
    };
    let ys = [e, e + t + o.stack];
    let mut cuts: Vec<Multi> = ys.iter().flat_map(|y| mortises([-w / 2.0, y + t / 2.0], false, &foot, t, o.play, tool)).collect();
    cuts.extend(xs.iter().flat_map(|x| mortises([*x, e + t], true, &under, t, o.play, tool)));
    let base = plate(area_of(round_rect(-w / 2.0 - 8.0, 0.0, w / 2.0 + 8.0, deep, 8.0f64.min(deep / 4.0))), &cuts)?;
    let pieces = vec![
        Piece::new("napkinBase", base, vec![Place::flat([0.0; 3])]),
        // die gravierte Seite der vorderen Platte zeigt nach vorn
        Piece::new("napkinFront", wall.clone(), vec![Place::front([0.0, ys[0] + t, t])]),
        Piece::new("napkinBack", wall, vec![Place::front([0.0, ys[1] + t, t])]),
        Piece::new("napkinRib", rib, xs.iter().map(|x| Place::side([x - t / 2.0, e + t, t])).collect()),
    ];
    let text = (o.strip > 0.0).then(|| (1, [-w / 2.0 + 8.0, up + 2.0, w / 2.0 - 8.0, up + o.strip]));
    Ok(Holder { pieces, text, size: [w + 16.0, deep, h + t], motif })
}

fn flat(o: &Opts) -> Result<Holder, String> {
    let (t, tool, a) = (o.t, o.tool, o.size + 6.0);
    // Rand neben den Wänden, Höhe der Wände über dem Boden
    let (e, hw) = ((1.5 * t).max(8.0), (o.stack + 10.0).max(30.0));
    let long = a + 2.0 * (t + e);
    let (up, foot) = (tabs(hw, 70.0, t), tabs(a, 70.0, t));
    // Wand mit weicher Mulde in der Mitte, damit man die Servietten greifen kann; x von 0 bis l
    let wall = |l: f64| -> Vec<XY> {
        let (c, half, deep) = (l / 2.0, 0.27 * a, 0.6 * hw);
        let r = 8.0f64.min(0.4 * deep);
        let mut p = vec![[0.0, 0.0], [l, 0.0], [l, hw], [c + half + r, hw], [c + half - r, hw - deep], [c - half + r, hw - deep], [c - half - r, hw], [0.0, hw]];
        p = soften(&p, 4.0, r.max(tool / 2.0));
        // die unteren Ecken bleiben eckig: dort steht die Wand auf
        let b = 6.0;
        crate::flatkit::union(area_of(p.clone()), &[crate::flatkit::rect(0.0, 0.0, b, b), crate::flatkit::rect(l - b, 0.0, l, b)]).map(|m| m[0][0].clone()).unwrap_or(p)
    };
    let shift = |q: &[XY], d: f64| q.iter().map(|q| [q[0] + d, q[1] + d]).collect::<Vec<XY>>();
    let ff = shift(&foot, e + t);
    let mut holes: Vec<Multi> = [e + t / 2.0, long - e - t / 2.0].iter().flat_map(|x| mortises([*x, 0.0], true, &up, t, o.play, tool)).collect();
    // Motive links und rechts neben der Mulde
    let mut motif = 0.0;
    if o.look != "none" && !o.tiles.is_empty() {
        let (x0, x1) = (e + t + 6.0, long / 2.0 - 0.27 * a - 10.0);
        let far = o.tiles[0].iter().map(|q| q[0].hypot(q[1])).fold(0.5, f64::max);
        let d = (x1 - x0).min(hw - 14.0) / (2.0 * far);
        if d >= 12.0 {
            motif = d;
            for (k, x) in [(x0 + x1) / 2.0, long - (x0 + x1) / 2.0].into_iter().enumerate() {
                let q = put(&o.tiles[k % o.tiles.len()], [x, hw / 2.0 + 1.0], d, 0.0);
                holes.push(opening(o, q));
            }
        }
    }
    let front = plate(with_tenons(area_of(wall(long)), &tenons([0.0, 0.0], [long, 0.0], &ff, t), tool)?, &holes)?;
    let side = {
        let mut q = tenons([0.0, 0.0], [a, 0.0], &foot, t);
        q.extend(tenons([a, 0.0], [a, hw], &up, t));
        q.extend(tenons([0.0, hw], [0.0, 0.0], &up, t));
        with_tenons(area_of(wall(a)), &q, tool)?
    };
    let s = long + 2.0 * e;
    // Boden: Wände bei e, dazwischen a; die Ecken liegen bei e + e
    let y = [e, e + t + a];
    let x = [2.0 * e, 2.0 * e + t + a];
    let mut cuts: Vec<Multi> = y.iter().flat_map(|y| mortises([e, y + t / 2.0], false, &ff, t, o.play, tool)).collect();
    cuts.extend(x.iter().flat_map(|x| mortises([x + t / 2.0, e + t], true, &foot, t, o.play, tool)));
    let deep = a + 2.0 * (t + e);
    let base = plate(area_of(round_rect(0.0, 0.0, s, deep, 8.0)), &cuts)?;
    let mut pieces = vec![
        Piece::new("napkinBase", base, vec![Place::flat([0.0; 3])]),
        Piece::new("napkinWall", front, y.iter().map(|y| Place::front([e, y + t, t])).collect()),
        Piece::new("napkinSide", side, x.iter().map(|x| Place::side([*x, e + t, t])).collect()),
    ];
    let mut text = None;
    if o.weight {
        // zwei Lagen, rund; in der Mitte das Motiv zum Anfassen oder der Text
        let r = 0.36 * a;
        let c = [s / 2.0, deep / 2.0, t + 0.45 * o.stack];
        let mut cuts = vec![];
        if o.strip > 0.0 {
            text = Some((pieces.len(), [-0.75 * r, -0.28 * r, 0.75 * r, 0.28 * r]));
        } else if !o.tiles.is_empty() && o.look != "none" {
            let q = put(&o.tiles[0], [0.0, 0.0], 0.95 * r, 0.0);
            cuts.push(opening(o, q));
        } else {
            cuts.push(area_of(circle([0.0, 0.0], 12.5)));
        }
        let disc = plate(area_of(circle([0.0, 0.0], r)), &cuts)?;
        pieces.push(Piece::new("napkinWeight", disc.clone(), vec![Place::flat([c[0], c[1], c[2] + t])]));
        pieces.push(Piece::new("napkinWeight", disc, vec![Place::flat(c)]));
    }
    Ok(Holder { pieces, text, size: [s, deep, hw + t], motif })
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    Opts { kind: kind.into(), size: 165.0, stack: 40.0, w: 150.0, h: 130.0, top: "arch".into(), look: "one".into(), small: 14.0, strip: 0.0, weight: true, cells: 3, cell: 60.0, tiles: vec![crate::boxpattern::tile("heart").unwrap(), crate::boxpattern::tile("star").unwrap()], t: 4.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;
    use crate::motifs::TOPS;

    #[test]
    fn every_caddy_goes_together() {
        for (w, h, cells, cell, stack, t, tool, strip) in [(200.0, 120.0, 3, 60.0, 40.0, 4.0, 0.0, 0.0), (240.0, 150.0, 4, 70.0, 30.0, 6.0, 3.0, 24.0), (160.0, 100.0, 1, 50.0, 25.0, 3.0, 0.0, 16.0), (330.0, 170.0, 5, 80.0, 60.0, 9.0, 6.0, 0.0)] {
            let o = Opts { w, h, cells, cell, stack, t, tool, strip, ..defaults("caddy") };
            let s = holder(&o).unwrap_or_else(|e| panic!("{w}: {e}"));
            assert_eq!(clash(&s.pieces, t, 0.03), None, "{w}");
            for p in &s.pieces {
                assert_eq!(p.area.len(), 1, "{w} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                assert!(th.0 > 0.7 * t, "{w} {}: {th:?}", p.name);
            }
            assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 4 + cells + 1 + 2);
            if let Some((i, b)) = s.text {
                assert!((0..=30).all(|k| (0..=4).all(|j| crate::kit::inside(&s.pieces[i].area, b[0] + (b[2] - b[0]) * k as f64 / 30.0, b[1] + (b[3] - b[1]) * j as f64 / 4.0))), "{w}: {b:?}");
                assert!(b[3] - b[1] > 0.6 * strip, "{b:?}");
            }
        }
        // von Hand: 10 + 4 + 60 + 4 + 40 + 4 + 10 tief
        assert_eq!(holder(&Opts { w: 200.0, h: 120.0, ..defaults("caddy") }).unwrap().size[1], 132.0);
        assert!(holder(&Opts { w: 100.0, ..defaults("caddy") }).is_err());
    }
    #[test]
    fn every_holder_goes_together() {
        for kind in ["stand", "flat"] {
            for top in TOPS {
                for look in LOOKS {
                    for (size, stack, t, tool, strip) in [(165.0, 40.0, 4.0, 0.0, 0.0), (125.0, 25.0, 3.0, 0.0, 20.0), (200.0, 60.0, 6.0, 3.0, 24.0)] {
                        let o = Opts { size, stack, top: top.into(), look: look.into(), t, tool, strip, w: size, ..defaults(kind) };
                        let s = holder(&o).unwrap();
                        let name = format!("{kind} {top} {look} {t}");
                        assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                        for p in &s.pieces {
                            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                            let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                            assert!(th.0 > 2.9, "{name} {}: {th:?}", p.name);
                        }
                        assert_eq!(s.motif > 0.0, look != "none", "{name}: {}", s.motif);
                        assert_eq!(s.text.is_some(), strip > 0.0, "{name}");
                    }
                }
            }
        }
    }
    /// von Hand, stehend: Boden 40 + 2 · (4 + 10) = 68 tief und 150 + 16 breit; zwischen den Platten sind genau 40 frei
    #[test]
    fn a_standing_one_by_hand() {
        let s = holder(&defaults("stand")).unwrap();
        assert_eq!((span(&s.pieces[0].area), s.size), ([-83.0, 0.0, 83.0, 68.0], [166.0, 68.0, 134.0]));
        assert_eq!(s.pieces[2].at[0].o[1] - 4.0 - s.pieces[1].at[0].o[1], 40.0);
    }
    /// liegend: die Servietten haben ringsum 3 mm Platz
    #[test]
    fn a_flat_one_by_hand() {
        let s = holder(&defaults("flat")).unwrap();
        let (f, x) = (&s.pieces[1].at, &s.pieces[2].at);
        assert_eq!((f[1].o[1] - 4.0 - f[0].o[1], x[1].o[0] - x[0].o[0] - 4.0), (171.0, 171.0));
        assert_eq!(s.pieces.len(), 5);
        assert_eq!(holder(&Opts { weight: false, ..defaults("flat") }).unwrap().pieces.len(), 3);
    }
}
