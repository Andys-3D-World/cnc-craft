//! KOPFHÖRERHALTER: ein Ständer aus zwei oder mehr gleichen Platten hintereinander, oben rund für den Bügel, oder drei Haken an einem
//! Brett für die Wand, die zusammen einen Bogen bilden.
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, tidy, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{gap, put};
use crate::polyclip::Multi;

pub const KINDS: [&str; 2] = ["stand", "wall"];
pub const BODIES: [&str; 3] = ["post", "wide", "head"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub body: String,
    /// Höhe bis zur Auflage (Wand: Höhe des Bretts), Breite des Bretts an der Wand
    pub h: f64,
    pub w: f64,
    /// Auflage: Breite des Bogens, Länge von vorn nach hinten (so breit wie der Bügel)
    pub rest: f64,
    pub band: f64,
    /// Platten je Ständer, Ständer hintereinander und ihr Abstand
    pub plates: usize,
    pub n: usize,
    pub pitch: f64,
    /// Boden: Breite und Tiefe (für einen Ständer)
    pub base: XY,
    pub cable: bool,
    pub tile: Vec<XY>,
    pub screw: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Text
    pub text: (usize, [f64; 4]),
    pub size: [f64; 3],
    /// Größe des Motivs, 0 = keins
    pub motif: f64,
}

/// so viel höher ist die Mitte des Bogens als seine Enden
pub fn sag(rest: f64) -> f64 {
    0.26 * rest
}

/// so groß muss der Boden mindestens sein, damit neben den Schlitzen genug stehen bleibt
pub fn least_base(o: &Opts) -> XY {
    let foot = o.rest * match o.body.as_str() { "wide" => 0.82, "head" => 1.05, _ => 0.8 };
    [foot + 16.0, o.band + 2.0 * (2.0 * o.t).max(12.0) + if o.cable { 10.0 } else { 0.0 }]
}

pub fn stand(o: &Opts) -> Result<Stand, String> {
    if o.kind == "stand" { standing(o) } else { wall(o) }
}

/// Bogen von rechts nach links: Breite `rest`, Scheitel bei (0, h)
fn bow(rest: f64, h: f64) -> Vec<XY> {
    let (s, c) = (sag(rest), rest / 2.0);
    let r = (c * c + s * s) / (2.0 * s);
    let a = (c / r).asin();
    (0..=72).map(|i| a - 2.0 * a * i as f64 / 72.0).map(|k| [r * k.sin(), h - r + r * k.cos()]).collect()
}
/// weicher Übergang von (x0, y0) nach (x1, y1), an beiden Enden senkrecht
fn ease(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<XY> {
    (0..=24).map(|i| i as f64 / 24.0).map(|k| [x0 + (x1 - x0) * k * k * (3.0 - 2.0 * k), y0 + (y1 - y0) * k]).collect()
}
/// Platte von vorn, Unterkante bei y = 0; dazu die halbe Breite unten und das Feld für Text (über der Unterkante)
fn body(o: &Opts) -> (Vec<XY>, f64, [f64; 4]) {
    let (h, c, s) = (o.h, o.rest / 2.0, sag(o.rest));
    let mut right: Vec<XY> = vec![];
    let foot;
    let text;
    match o.body.as_str() {
        "wide" => {
            // unten etwas schmaler, damit die Hörer frei hängen
            foot = 0.82 * c;
            right.extend(ease(foot, 0.0, 0.7 * c, 0.45 * h));
            right.extend(ease(0.7 * c, 0.45 * h, c, h - s - 10.0));
            text = [-0.62 * c, 0.1 * h, 0.62 * c, 0.34 * h];
        }
        "head" => {
            // Schultern, Hals, Kopf: die Auflage ist der Scheitel
            foot = 1.05 * c;
            let (neck, ry) = (0.42 * c, (0.66 * o.rest).min(0.36 * h));
            let cy = h - ry;
            right.push([foot, 0.0]);
            right.push([foot, 0.16 * h]);
            right.extend((0..=24).map(|i| i as f64 / 24.0 * std::f64::consts::FRAC_PI_2).map(|a| [neck + (foot - neck) * a.cos(), 0.16 * h + 0.12 * h * a.sin()]));
            // Kinn: bis dort, wo der Kopf so schmal ist wie der Hals
            let a0 = -((neck / c).acos());
            right.extend((0..=48).map(|i| a0 + (std::f64::consts::FRAC_PI_2 - a0) * i as f64 / 48.0).map(|a| [c * a.cos(), cy + ry * a.sin()]));
            text = [-0.8 * foot, 0.045 * h, 0.8 * foot, 0.19 * h];
        }
        _ => {
            foot = 0.8 * c;
            let neck = (0.36 * c).max(2.5 * o.t);
            right.extend(ease(foot, 0.0, neck, 0.3 * h));
            right.push([neck, h - s - 26.0]);
            right.push([c, h - s - 12.0]);
            text = [-0.55 * foot, 5.0, 0.55 * foot, 0.13 * h];
        }
    }
    if o.body != "head" {
        right.extend(bow(o.rest, h).into_iter().take(36));
    }
    let left: Vec<XY> = right.iter().rev().map(|q| [-q[0], q[1]]).collect();
    let mut ring = right;
    if o.body != "head" {
        ring.push([0.0, h]);
    }
    ring.extend(left);
    ring.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    (tidy(soften(&ring, 4.0, 10.0)), foot, text)
}

fn standing(o: &Opts) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let (ring, foot, field) = body(o);
    // Querstäbe durch alle Platten: zwei unter dem Bogen, einer weiter unten
    let bar = (2.5 * t).max(12.0);
    let k = o.plates.max(2);
    let space = (o.band - k as f64 * t) / (k - 1) as f64;
    if space < 5.0 || o.h < sag(o.rest) + 80.0 {
        return Err("small".into());
    }
    let zb = o.h - sag(o.rest) - 6.0 - bar / 2.0;
    let dx = 0.22 * o.rest;
    let mut bars = vec![[-dx, zb], [dx, zb]];
    let low = o.h * if o.body == "head" { 0.24 } else { 0.42 };
    bars.push([0.0, low]);
    let mut holes: Vec<Multi> = bars.iter().flat_map(|c| mortises([c[0], c[1] - bar / 2.0], true, &[[0.0, bar]], t, o.play, tool)).collect();
    let mut out = Stand::default();
    if o.tile.len() > 2 {
        // zwischen den Stäben, so groß wie möglich
        let far = o.tile.iter().map(|q| q[0].hypot(q[1])).fold(0.5, f64::max);
        let margin = (1.5 * t).max(6.0);
        let (y0, y1) = (low + bar / 2.0, zb - bar / 2.0);
        let near = |q: XY| bars.iter().map(|b| ((q[0] - b[0]).abs() - t / 2.0).max(0.0).hypot(((q[1] - b[1]).abs() - bar / 2.0).max(0.0))).fold(f64::MAX, f64::min);
        let (c, r) = (0..=100).map(|i| [0.0, y0 + (y1 + bar - y0) * i as f64 / 100.0]).map(|c| (c, gap(&ring, c).min(near(c)) - margin)).fold(([0.0; 2], 0.0), |b, q| if q.1 > b.1 { q } else { b });
        if r / far >= 14.0 {
            out.motif = r / far;
            holes.push(area_of(tidy(soften(&put(&o.tile, c, out.motif, 0.0), tool / 2.0, 0.6))));
        }
    }
    let at = tabs(2.0 * foot, 60.0, t);
    // ganz unten ist die Platte eckig, dort steht sie auf
    let solid = union(area_of(ring), &[rect(-foot, 0.0, foot, 4.0)])?;
    let area = plate(with_tenons(solid, &tenons([-foot, 0.0], [foot, 0.0], &at, t), tool)?, &holes)?;
    let [bw, bd] = o.base;
    let deep = bd + (o.n.max(1) - 1) as f64 * o.pitch;
    let mut ys: Vec<f64> = vec![];
    for i in 0..o.n.max(1) {
        let y0 = bd / 2.0 + i as f64 * o.pitch - o.band / 2.0;
        ys.extend((0..k).map(|j| y0 + j as f64 * (space + t)));
    }
    let mut cuts: Vec<Multi> = ys.iter().flat_map(|y| mortises([-foot, y + t / 2.0], false, &at, t, o.play, tool)).collect();
    if o.cable {
        // Kerben hinten: rund für das Kabel, davor schmaler, damit es bleibt
        for x in [-0.25 * bw, 0.25 * bw] {
            cuts.push(union(area_of(circle([x, deep - 11.0], 3.5f64.max(tool / 2.0 + 0.1))), &[rect(x - 2.0f64.max(tool / 2.0 + 0.05), deep - 11.0, x + 2.0f64.max(tool / 2.0 + 0.05), deep + 1.0)])?);
        }
    }
    let floor = cut(area_of(round_rect(-bw / 2.0, 0.0, bw / 2.0, deep, 12.0)), &cuts)?;
    let front = ys.iter().map(|y| Place::front([0.0, y + t, t])).collect::<Vec<_>>();
    let strip = rect(0.0, 0.0, o.band, bar);
    let mut place = vec![];
    for i in 0..o.n.max(1) {
        for b in &bars {
            place.push(Place::side([b[0] - t / 2.0, ys[i * k], t + b[1] - bar / 2.0]));
        }
    }
    out.pieces = vec![
        Piece::new("phoneFront", area.clone(), front[..1].to_vec()),
        Piece::new("phonePlate", area, front[1..].to_vec()),
        Piece::new("phoneBar", strip, place),
        Piece::new("phoneBase", floor, vec![Place::flat([0.0; 3])]),
    ];
    out.text = (0, field);
    out.size = [bw.max(o.rest), deep, o.h + t];
    Ok(out)
}

fn wall(o: &Opts) -> Result<Stand, String> {
    let (w, h, t, tool) = (o.w, o.h, o.t, o.tool);
    // die äußeren Haken sitzen tiefer, zusammen ergibt es einen Bogen
    let sp = 0.38 * o.rest;
    let s = sag(o.rest) * (sp / (o.rest / 2.0)).powi(2);
    let hook = (0.75 * o.band + 16.0).max(5.0 * t);
    let nose = 11.0;
    let reach = o.band + 8.0 + 9.0;
    let top = 14.0 + s + hook;
    if h < top + 30.0 || w < 2.0 * sp + 40.0 {
        return Err("small".into());
    }
    let at = tabs(hook, 60.0, t);
    let arm = {
        // Mulde so lang wie der Bügel breit ist, vorn eine Nase
        let ring = vec![[0.0, 0.0], [0.35 * reach, 0.16 * hook], [reach, hook - 14.0], [reach, hook + nose], [reach - 9.0, hook + nose], [reach - 9.0, hook], [0.0, hook]];
        let ring = tidy(soften(&ring, 3.0, 4.0));
        let body = union(area_of(ring), &[rect(0.0, 0.0, 4.0, hook)])?;
        with_tenons(body, &tenons([0.0, hook], [0.0, 0.0], &at.iter().map(|q| [hook - q[1], hook - q[0]]).collect::<Vec<_>>(), t), tool)?
    };
    let xs = [(-sp, 14.0), (0.0, 14.0 + s), (sp, 14.0)];
    let mut holes: Vec<Multi> = xs.iter().flat_map(|(x, z)| mortises([w / 2.0 + x, *z], true, &at, t, o.play, tool)).collect();
    if o.screw > 0.0 {
        let a = o.screw + 7.0;
        let r = (o.screw / 2.0).max(tool / 2.0);
        holes.extend([[a, h - a], [w - a, h - a], [w / 2.0 - sp / 2.0, 14.0 + 0.4 * hook], [w / 2.0 + sp / 2.0, 14.0 + 0.4 * hook]].map(|c| area_of(circle(c, r))));
    }
    let board = cut(area_of(round_rect(0.0, 0.0, w, h, 12.0f64.min(w / 6.0))), &holes)?;
    let mut out = Stand { size: [w, t + reach, h], ..Default::default() };
    out.pieces = vec![
        Piece::new("phoneBoard", board, vec![Place::front([0.0, t, 0.0])]),
        Piece::new("phoneHook", arm, xs.iter().map(|(x, z)| Place { o: [w / 2.0 + x + t / 2.0, 0.0, *z], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect()),
    ];
    let e = if o.screw > 0.0 { 2.0 * o.screw + 13.0 } else { 10.0 };
    out.text = (0, [e, top + 14.0, w - e, h - 9.0]);
    Ok(out)
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), body: "post".into(), h: 250.0, w: 150.0, rest: 100.0, band: 32.0, plates: 2, n: 1, pitch: 110.0, base: [150.0, 130.0], cable: true, tile: vec![], screw: 4.0, t: 5.0, play: 0.15, tool: 0.0 };
    if kind == "wall" { Opts { h: 130.0, ..o } } else { o }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_stand_goes_together() {
        for body in BODIES {
            for (h, rest, band, plates, n, t, tool) in [(250.0, 100.0, 32.0, 2, 1, 5.0, 0.0), (220.0, 80.0, 30.0, 3, 2, 3.0, 0.0), (300.0, 120.0, 40.0, 2, 3, 9.0, 6.0)] {
                let o = Opts { body: body.into(), h, rest, band, plates, n, t, tool, tile: circle([0.0, 0.0], 0.5), ..defaults("stand") };
                let s = stand(&o).unwrap();
                let name = format!("{body} {t}");
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), n * (plates + 3) + 1, "{name}");
                for p in &s.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 2.9, "{name} {}: {th:?}", p.name);
                }
                if body != "post" {
                    assert!(s.motif >= 14.0, "{name}: {}", s.motif);
                }
                let (i, q) = s.text;
                let s = stand(&Opts { tile: vec![], ..o }).unwrap();
                assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&s.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
            }
        }
    }
    #[test]
    fn a_hook_for_the_wall() {
        for (rest, band, t, tool, screw) in [(100.0, 32.0, 5.0, 0.0, 4.0), (80.0, 28.0, 3.0, 0.0, 0.0), (110.0, 40.0, 9.0, 6.0, 5.0)] {
            let o = Opts { rest, band, t, tool, screw, ..defaults("wall") };
            let s = stand(&o).unwrap();
            assert_eq!(clash(&s.pieces, t, 0.03), None, "{t}");
            for p in &s.pieces {
                assert_eq!(p.area.len(), 1, "{t} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                assert!(th.0 > 3.0, "{t} {}: {th:?}", p.name);
            }
            let q = s.text.1;
            assert!(q[2] - q[0] > 80.0 && q[3] - q[1] > 10.0, "{q:?}");
        }
    }
    /// von Hand: die Auflage ist 250 über dem Boden, der Bogen 100 breit und 26 hoch, vorn und hinten stehen die Platten 32 auseinander
    #[test]
    fn a_stand_by_hand() {
        let s = stand(&defaults("stand")).unwrap();
        let b = span(&s.pieces[0].area);
        assert!((b[3] - 250.0).abs() < 0.05 && (b[2] - b[0] - 100.0).abs() < 1.0, "{b:?}");
        assert_eq!((sag(100.0), s.size), (26.0, [150.0, 130.0, 255.0]));
        let (f, k) = (s.pieces[0].at[0].o[1], s.pieces[1].at[0].o[1]);
        // vorderste Fläche der vorderen bis hinterste Fläche der hinteren Platte
        assert!((k - (f - 5.0) - 32.0).abs() < 1e-9);
    }
}
