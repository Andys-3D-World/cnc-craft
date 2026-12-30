//! WINDSPIEL aus Ringen, die ineinander liegen: `bend` = ein Stück Blech, die Ringe hängen oben und unten an schmalen Stegen und werden von
//! Hand verdreht; `thread` = lose Ringe auf einer Schnur. Alles liegt um die Achse x = 0, oben hängt es an einem Loch.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, cut, rect, soften, span, tidy, union, XY};
use crate::kit::{Piece, Place};
use crate::motifs::{bounds, finer, gap, put, widest};
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, polygon_area};

/// Umrisse der Ringe: eigene aus boxpattern.rs, dahinter die aus contours.rs, die links und rechts gleich sind
pub const FORMS: [&str; ALL.len() - 2] = join(&["circle", "hex", "diamond"], &["hexagon", "arch", "ghost", "tulip", "whale"]);
#[cfg(test)]
pub const KINDS: [&str; 2] = ["thread", "bend"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Umriss (beliebige Größe, links und rechts gleich) und die größere Seite
    pub form: Vec<XY>,
    pub size: f64,
    /// Zahl der Ringe um die Mitte, ihre Breite und der Spalt dazwischen
    pub n: usize,
    pub ring: f64,
    pub gap: f64,
    /// bend: Breite der Stege
    pub link: f64,
    /// Mitte: eigene Form (Ø 1), leer = wie außen
    pub core: Vec<XY>,
    /// Loch zum Aufhängen und unten noch eins; thread: Löcher für die Schnur
    pub eye: f64,
    pub low: bool,
    pub cord: f64,
    pub t: f64,
    /// so viele Grad steht jeder Ring weiter als der davor (nur für das Bild)
    pub turn: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Spin {
    /// was geschnitten wird
    pub pieces: Vec<Piece>,
    /// verdreht, für die 3D-Ansicht
    pub shown: Vec<Piece>,
    /// Ringe, die hineinpassen, ohne die Mitte
    pub rings: usize,
    /// dünnste Stelle neben einem Loch für die Schnur
    pub web: f64,
    pub size: XY,
}

fn shrink(p: &[XY], d: f64) -> Option<Vec<XY>> {
    offset_polygon(p, -d, 0.01).into_iter().filter(|r| r.len() > 2 && cross(r, 0.0).is_some()).max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()))
}
/// tiefster und höchster Punkt eines Rings an der Stelle x
fn cross(r: &[XY], x: f64) -> Option<[f64; 2]> {
    let n = r.len();
    let mut b = [f64::MAX, f64::MIN];
    for i in 0..n {
        let (a, c) = (r[i], r[(i + 1) % n]);
        if (a[0] > x) != (c[0] > x) {
            let y = a[1] + (c[1] - a[1]) * (x - a[0]) / (c[0] - a[0]);
            b = [b[0].min(y), b[1].max(y)];
        }
    }
    (b[1] > b[0]).then_some(b)
}
/// Form in einen Ring einpassen: so groß, dass überall `free` bleibt
fn fit(tile: &[XY], hole: &[XY], free: f64) -> Option<Vec<XY>> {
    let q = bounds(hole);
    let mut best: Option<(f64, Vec<XY>)> = None;
    for i in 0..=24 {
        let at = [0.0, q[1] + (q[3] - q[1]) * i as f64 / 24.0];
        let (mut lo, mut hi) = (0.0, (q[2] - q[0]).max(q[3] - q[1]));
        for _ in 0..18 {
            let m = (lo + hi) / 2.0;
            if put(tile, at, m, 0.0).iter().all(|p| gap(hole, *p) >= free) { lo = m } else { hi = m }
        }
        if best.as_ref().is_none_or(|b| lo > b.0 + 1e-6) {
            best = Some((lo, put(tile, at, lo, 0.0)));
        }
    }
    best.filter(|b| b.0 > 5.0).map(|b| b.1)
}

/// `n` Ringe (Umriss, Loch) und die Mitte; `None`, wenn sie nicht hineinpassen oder die Mitte schmaler als 2 · `need` wird
type Nest = (Vec<(Vec<XY>, Vec<XY>)>, Vec<XY>);
fn nest(o: &Opts, form: &[XY], n: usize, r: f64, need: f64) -> Option<Nest> {
    let mut rings: Vec<(Vec<XY>, Vec<XY>)> = vec![];
    let mut out = form.to_vec();
    for _ in 0..n {
        // Ecken im Loch so rund, wie der Fräser kommt
        let inner = tidy(soften(&shrink(&out, o.ring)?, r, 0.0));
        let next = tidy(soften(&shrink(&inner, o.gap)?, 1.0, 0.0));
        cross(&next, 0.0)?;
        rings.push((out, inner));
        out = next;
    }
    if o.core.len() > 2 {
        // Spitzen (Herz, Stern) etwas rund, Kerben so weit wie der Fräser
        out = tidy(soften(&fit(&finer(&o.core, 4), &rings.last()?.1, o.gap)?, 1.0, r));
    }
    (widest(&out).1 >= need).then_some((rings, out))
}

pub fn spin(o: &Opts) -> Result<Spin, String> {
    let b = bounds(&o.form);
    let k = o.size / (b[2] - b[0]).max(b[3] - b[1]);
    let r = (o.tool / 2.0).max(0.5);
    let form = soften(&put(&finer(&o.form, 5), [-(b[0] + b[2]) / 2.0 * k, -(b[1] + b[3]) / 2.0 * k], k, 0.0), 1.0, r);
    let bend = o.kind != "thread";
    let need = if bend { 2.5 } else { o.cord + 3.5 };
    let (rings, core) = (1..=o.n.max(1)).rev().find_map(|n| nest(o, &form, n, r, need)).ok_or("small")?;
    let mut areas: Vec<Multi> = rings.iter().map(|(a, b)| cut(area_of(a.clone()), &[area_of(b.clone())])).collect::<Result<_, _>>()?;
    areas.push(area_of(core.clone()));
    let edge = |i: usize| if i < rings.len() { &rings[i].0 } else { &core };

    // --- Öse oben, auf Wunsch unten: ein Ring aus Material, der ein Stück im äußersten Ring sitzt
    let e = (0.6 * o.ring).max(3.0);
    let rad = o.eye / 2.0 + e;
    let [y0, y1] = cross(&form, 0.0).ok_or("small")?;
    let mut eyes = vec![[0.0, y1 + o.eye / 2.0 + 0.2 * e]];
    if o.low {
        eyes.push([0.0, y0 - o.eye / 2.0 - 0.2 * e]);
    }
    let round = |r: f64| eyes.iter().map(|c| area_of(circle(*c, r))).collect::<Vec<_>>();
    areas[0] = cut(union(areas[0].clone(), &round(rad))?, &round(o.eye / 2.0))?;

    // --- Stege zwischen dem Loch eines Rings und dem nächsten Umriss, oben und unten auf der Achse
    let h = o.link / 2.0;
    let mut links: Vec<Vec<Multi>> = vec![];
    for i in 0..rings.len() {
        let at = |p: &[XY], k: usize| -> Vec<f64> { [-h, 0.0, h].iter().filter_map(|x| cross(p, *x)).map(|c| c[k]).collect() };
        let (hole, next) = (&rings[i].1, edge(i + 1));
        let ov = (0.35 * o.ring).min(2.0);
        let most = |l: Vec<f64>| l.into_iter().fold(f64::MIN, f64::max);
        let min = |l: Vec<f64>| l.into_iter().fold(f64::MAX, f64::min);
        links.push(vec![rect(-h, min(at(next, 1)) - ov, h, most(at(hole, 1)) + ov), rect(-h, min(at(hole, 0)) - ov, h, most(at(next, 0)) + ov)]);
    }
    let mut res = Spin { rings: rings.len(), web: f64::MAX, ..Default::default() };
    if bend {
        let mut all: Vec<Multi> = areas[1..].to_vec();
        all.extend(links.iter().flatten().cloned());
        res.pieces.push(Piece::new("spinSheet", union(areas[0].clone(), &all)?, vec![Place::front([0.0; 3])]));
    } else {
        // Löcher für die Schnur: im Ring in der Mitte des Materials auf der Achse, in der Mitte am Rand
        let c = o.cord / 2.0;
        for (i, a) in areas.iter_mut().enumerate() {
            let (rim, inner) = (edge(i), rings.get(i).map(|r| &r.1));
            let [lo, hi] = cross(rim, 0.0).ok_or("small")?;
            // Luft um das Loch, höchstens so viel, wie nötig ist; von oben und von unten gesucht
            let room = |y: f64| gap(rim, [0.0, y]).min(inner.map_or(f64::MAX, |r| -gap(r, [0.0, y]))).min(c + 2.5);
            let find = |from: f64, to: f64| (0..=300).map(|k| from + (to - from) * k as f64 / 300.0).fold((f64::MIN, from), |m, y| if room(y) > m.0 + 1e-3 { (room(y), y) } else { m });
            let (up, down) = (find(hi, (lo + hi) / 2.0), find(lo, (lo + hi) / 2.0));
            res.web = res.web.min(up.0.min(down.0) - c);
            let spots = [up.1, down.1];
            *a = cut(a.clone(), &spots.map(|y| area_of(circle([0.0, y], c))))?;
        }
    }
    let low = areas.iter().map(|a| span(a)[1]).fold(f64::MAX, f64::min);
    let s = areas.iter().map(span).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |m, b| [m[0].min(b[0]), m[1].min(b[1]), m[2].max(b[2]), m[3].max(b[3])]);
    res.size = [s[2] - s[0], s[3] - s[1]];
    for (i, a) in areas.iter().enumerate() {
        let w = (i as f64 * o.turn).to_radians();
        let u = [w.cos(), w.sin(), 0.0];
        // die Achse geht durch die Mitte der Dicke
        let place = Place { o: [-w.sin() * o.t / 2.0, w.cos() * o.t / 2.0, -low], u, v: [0.0, 0.0, 1.0] };
        let name = if i == rings.len() { "spinCore" } else { "spinRing" };
        if !bend {
            res.pieces.push(Piece::new(name, a.clone(), vec![place]));
        }
        let mut seen = a.clone();
        if bend && i > 0 {
            seen = union(seen, &links[i - 1])?;
        }
        res.shown.push(Piece::new(name, seen, vec![place]));
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxpattern::tile;
    use crate::flatkit::thinnest;
    use crate::kit::clash;

    fn defaults() -> Opts {
        Opts { kind: "bend".into(), form: tile("circle").unwrap(), size: 200.0, n: 5, ring: 8.0, gap: 4.0, link: 4.0, core: vec![], eye: 5.0, low: false, cord: 2.0, t: 1.0, turn: 15.0, tool: 0.0 }
    }
    #[test]
    fn every_spinner_holds_together() {
        std::thread::scope(|s| {
            for form in FORMS {
                s.spawn(move || {
                    for kind in KINDS {
                        for (n, core, tool, low, size) in [(5, "", 0.0, false, 200.0), (3, "heart", 3.0, true, 260.0), (9, "star", 0.0, true, 300.0)] {
                            let o = Opts { kind: kind.into(), form: tile(form).unwrap(), n, core: tile(core).unwrap_or_default(), tool, low, size, t: if kind == "bend" { 1.0 } else { 3.0 }, ..defaults() };
                            let name = format!("{form} {kind} {n} {core}");
                            let r = spin(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                            assert!(r.rings >= 2 && r.rings <= n, "{name}: {}", r.rings);
                            // Blech: ein Stück; Schnur: je Ring eins und die Mitte
                            assert_eq!(r.pieces.len(), if kind == "bend" { 1 } else { r.rings + 1 }, "{name}");
                            assert_eq!(r.shown.len(), r.rings + 1);
                            for p in r.pieces.iter().chain(&r.shown) {
                                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                                assert!(th.0 > 1.9, "{name} {}: {th:?}", p.name);
                            }
                            // links und rechts gleich
                            let b = span(&r.pieces[0].area);
                            assert!((b[0] + b[2]).abs() < 0.3, "{name}: {b:?}");
                            if kind == "thread" {
                                assert_eq!(clash(&r.shown, o.t, 0.03), None, "{name}");
                            }
                        }
                    }
                });
            }
        });
    }
    /// von Hand: Kreis 200, Ringe 8, Spalt 4 → Umrisse 200, 176, 152, 128, 104 und die Mitte 80
    #[test]
    fn rings_by_hand() {
        let r = spin(&Opts { kind: "thread".into(), ..defaults() }).unwrap();
        let wide: Vec<f64> = r.pieces.iter().map(|p| { let b = span(&p.area); ((b[2] - b[0]) * 10.0).round() / 10.0 }).collect();
        assert_eq!(wide, [200.0, 176.0, 152.0, 128.0, 104.0, 80.0]);
        // Öse: 5 / 2 + 0,2 · 4,8 über dem Rand und 5 / 2 + 4,8 herum
        assert!((r.size[1] - (200.0 + 3.46 + 7.3)).abs() < 0.05, "{:?}", r.size);
        assert!(spin(&Opts { size: 20.0, ..defaults() }).is_err());
        assert_eq!(spin(&Opts { size: 100.0, n: 12, ..defaults() }).unwrap().rings, 3);
    }
}
