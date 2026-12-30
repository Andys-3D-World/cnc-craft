//! SCHMUCKSTÄNDER: ein Baum aus zwei gekreuzten Platten für Ketten und Ringe, eine stehende Tafel für Ohrringe oder eine Büste
//! für Halsketten. Welt: x nach rechts, y nach hinten, z nach oben; die Mitte ist x = 0.
use crate::flatkit::{area_of, circle, cut, rect, ribbon, round_rect, slot, soften, tidy, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{bounds, gap, panel, put};
use crate::polyclip::Multi;
use crate::seasonshapes::smooth_half;

pub const KINDS: [&str; 3] = ["tree", "board", "bust"];
pub const HANGS: [&str; 2] = ["holes", "bars"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Breite und Höhe über alles, Ø oder Tiefe des Bodens
    pub w: f64,
    pub h: f64,
    pub base: f64,
    /// Baum: Äste übereinander je Platte
    pub levels: usize,
    /// Tafel: Form, Löcher oder Querstege, Abstand der Löcher und der Reihen
    pub top: String,
    pub hang: String,
    pub pitch: f64,
    pub drop: f64,
    pub hole: f64,
    /// Büste: Neigung nach hinten in Grad, Kerben für Ketten je Seite
    pub lean: f64,
    pub notches: usize,
    /// Motiv oben auf dem Baum (Ø 1)
    pub tile: Vec<XY>,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Text
    pub text: Option<(usize, [f64; 4])>,
    pub size: [f64; 3],
    /// so viele Löcher, Äste oder Stege zum Aufhängen
    pub places: usize,
}

pub fn stand(o: &Opts) -> Result<Stand, String> {
    match o.kind.as_str() {
        "board" => board(o),
        "bust" => bust(o),
        _ => tree(o),
    }
}
fn small<T>() -> Result<T, String> {
    Err("small".into())
}

// ------------------------------------------------------------------ Baum

/// halbe Breite des Stamms: neben dem Schlitz bleibt auf jeder Seite genug stehen
fn trunk(t: f64) -> f64 {
    t / 2.0 + (1.1 * t).max(4.5)
}
/// Zapfen im Boden: von der Mitte aus, dann die halbe Breite des Fußes
fn feet(t: f64) -> [f64; 3] {
    let a = t / 2.0 + (1.1 * t).max(5.0);
    let b = a + (2.2 * t).max(9.0);
    [a, b, b + 4.0]
}
/// kleinster Boden für den Baum: Fuß, Platz für Ringe und der Rand
pub fn least_base(t: f64) -> f64 {
    2.0 * (feet(t)[2] + 12.0 + brim(t))
}
fn brim(t: f64) -> f64 {
    (2.0 * t).max(8.0)
}

fn tree(o: &Opts) -> Result<Stand, String> {
    let area = |p: &crate::polyclip::Poly| p.first().map_or(0.0, |r| crate::polyoffset::polygon_area(r).abs());
    let (t, tool) = (o.t, o.tool);
    let b = trunk(t);
    let [x0, x1, foot] = feet(t);
    let head = if o.tile.is_empty() { 0.0 } else { (0.25 * o.w).clamp(26.0, 60.0) };
    // Motiv: seine Unterkante über der Mitte des Stamms, ein Stück im Holz
    // was am Motiv dünner als 2,5 mm ist (Fühler, Spitzen), fällt weg: es bräche sofort ab
    let crown = if head > 0.0 { tidy(soften(&put(&o.tile, [0.0; 2], head, 0.0), 1.25, 0.0)) } else { vec![] };
    let low = (0..200).map(|i| head * (i as f64 / 200.0 - 0.5)).find(|y| gap(&crown, [0.0, *y]) > 0.0).unwrap_or(-0.5 * head);
    let sunk = 0.14 * head;
    let h = o.h - t - if head > 0.0 { bounds(&crown)[3] - low - sunk } else { 0.0 };
    let n = o.levels.max(1);
    let wide = (2.0 * t).max(8.0);
    let step = |z: f64| if n > 1 { (z - 0.30 * h) / (n as f64 - 0.5) } else { z - 0.30 * h };
    // Ast Nummer i: so weit reicht er zur Seite, so viel geht er am Ende nach oben (höchstens der Abstand der Äste)
    let reach = |i: usize| (o.w / 2.0 - wide * 0.6) * (1.0 - 0.45 * i as f64 / (n - 1).max(1) as f64);
    let rise = |i: usize, step: f64| (0.42 * reach(i)).min(0.85 * step);
    // der oberste Ast bleibt unter der Höhe über alles
    let mut z1 = h - wide * 1.5;
    while z1 > 0.4 * h && z1 + rise(n - 1, step(z1)) + wide * 0.5 > o.h - t {
        z1 -= 1.0;
    }
    let (z0, step) = (0.30 * h, step(z1));
    if o.base < least_base(t) - 1e-6 || step < wide + 8.0 || o.w < 4.0 * foot || h < 6.0 * foot {
        return small();
    }
    let round = (0.65 * wide).max(tool / 2.0);
    // Umriss einer Platte: Stamm mit weichem Fuß, dazu Äste, die am Ende steil nach oben gehen
    let body = |shift: f64| -> Result<Multi, String> {
        let flare = |s: f64| b + (foot - b) * (1.0 - s).powi(3);
        let side: Vec<XY> = (0..=24).map(|i| i as f64 / 24.0).map(|s| [flare(s), 3.0 + s * 1.6 * foot]).collect();
        let mut stem: Vec<XY> = vec![[-foot, 0.0], [foot, 0.0]];
        stem.extend(&side);
        // oben rund, das Motiv sitzt darauf ohne Ecken daneben; die Platte mit dem Schlitz von oben bleibt gerade
        if shift > 0.0 {
            stem.extend([[b, h], [-b, h]]);
        }
        stem.extend((0..=24).filter(|_| shift == 0.0).map(|i| i as f64 / 24.0 * std::f64::consts::PI).map(|a| [b * a.cos(), h - 0.8 * b + 0.8 * b * a.sin()]));
        stem.extend(side.iter().rev().map(|q| [-q[0], q[1]]));
        let mut arms = vec![];
        for i in 0..n {
            let z = z0 + step * (i as f64 + shift);
            let (reach, rise) = (reach(i), rise(i, step));
            for s in [1.0, -1.0] {
                // Bogen: erst fast waagerecht, dann nach oben
                let line: Vec<XY> = (0..=40).map(|j| j as f64 / 40.0).map(|a| [s * reach * (a * 1.35 - 0.35 * a * a), z - wide * 0.3 + rise * a.powf(2.6)]).collect();
                arms.push(ribbon(&line, wide));
                arms.push(area_of(circle(line[40], wide * 0.68)));
            }
        }
        let m = union(area_of(stem), &arms)?;
        if m.len() != 1 {
            return small();
        }
        // die Winkel zwischen Stamm und Ästen werden rund, dort bricht sonst Holz aus
        Ok(area_of(tidy(soften(&m[0][0], 1.0, round))))
    };
    let (p, mid) = ((t + o.play) / 2.0, h / 2.0);
    let peg = |x: f64| rect(x, -t, x + x1 - x0, 0.5);
    // Zapfen, dann der halbe Schlitz: eine Platte von unten, die andere von oben
    let mut a = with_tenons(body(0.0)?, &[peg(x0), peg(-x1)], tool)?;
    let bb = with_tenons(body(0.5)?, &[peg(x0), peg(-x1)], tool)?;
    if head > 0.0 {
        a = union(a, &[area_of(put(&crown, [0.0, h - sunk - low], 1.0, 0.0))])?;
        // nur der Übergang vom Stamm zum Motiv wird rund, die Einschnitte im Motiv bleiben. Gerechnet wird nur mit dem Stück
        // rundherum: der ganze Baum bräuchte dafür eine Sekunde
        let both = |a: Multi, r: [f64; 4]| crate::polyclip::run(crate::polyclip::Op::Intersection, &[a, rect(r[0], r[1], r[2], r[3])]);
        let near = [-b - round, h - 1.5 * b - 2.0 * round, b + round, h + 0.12 * head];
        let part = both(a.clone(), [near[0] - 2.0 * round, near[1] - 2.0 * round, near[2] + 2.0 * round, near[3] + 2.0 * round])?;
        if let Some(q) = part.iter().max_by(|p, q| area(p).total_cmp(&area(q))).filter(|q| q.len() == 1) {
            a = union(a, &[both(area_of(soften(&q[0], 0.0, round)), near)?])?;
            // wo das runde Stück aufhört, bleiben sonst Stufen von einem tausendstel Millimeter
            a = a.into_iter().take(1).flat_map(|p| area_of(crate::polyoffset::simplify_polygon(&p[0][..p[0].len() - 1], 0.01))).collect();
        }
    }
    let a = cut(a, &[area_of(slot(-p, -5.0, p, mid + o.play / 2.0, tool, [false, false, true, true]))])?;
    let bb = cut(bb, &[area_of(slot(-p, mid - o.play / 2.0, p, h + 5.0, tool, [true, true, false, false]))])?;
    let r = o.base / 2.0;
    let q = [[x0, x1], [-x1, -x0]];
    let mut holes = mortises([0.0, 0.0], false, &q, t, o.play, tool);
    holes.extend(mortises([0.0, 0.0], true, &q, t, o.play, tool));
    let floor = plate(area_of(circle([0.0, 0.0], r)), &holes)?;
    let ring = cut(area_of(circle([0.0, 0.0], r)), &[area_of(circle([0.0, 0.0], r - brim(t)))])?;
    let turn = Place { o: [-t / 2.0, 0.0, t], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0] };
    let pieces = vec![
        Piece::new("jwlTree", a, vec![Place::front([0.0, t / 2.0, t])]),
        Piece::new("jwlTree", bb, vec![turn]),
        Piece::new("base", floor, vec![Place::flat([0.0; 3])]),
        Piece::new("jwlRim", ring, vec![Place::flat([0.0, 0.0, t])]),
    ];
    let w = o.w.max(o.base);
    Ok(Stand { pieces, text: None, size: [w, w, o.h], places: 4 * n })
}

// ------------------------------------------------------------------ Tafel

fn board(o: &Opts) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let h = o.h - t;
    let shape = |h: f64| tidy(soften(&panel(&o.top, o.w, h), 3.0, 0.0));
    // eine Spitze verliert beim Runden etwas Höhe
    let ring = shape(2.0 * h - bounds(&shape(h))[3]);
    // die Tafel steht hinter der Ablage, dahinter zwei Stützen
    let behind = (0.4 * o.base).max(25.0);
    let front = o.base - behind - t;
    let (sh, sx) = ((0.42 * h).min(1.6 * behind + 20.0), 0.5 * o.w - (2.0 * t).max(16.0));
    if front < 20.0 || sx < 12.0 || h < 60.0 {
        return small();
    }
    let up = tabs(sh - 8.0, 60.0, t);
    let pegs = tabs(o.w - 10.0, 70.0, t).iter().map(|q| [q[0] - o.w / 2.0 + 5.0, q[1] - o.w / 2.0 + 5.0]).collect::<Vec<_>>();
    let mut holes = mortises([sx, 4.0], true, &up, t, o.play, tool);
    holes.extend(mortises([-sx, 4.0], true, &up, t, o.play, tool));
    let web = (0.8 * t).max(3.0);
    let keep = |q: XY, r: f64| holes.iter().flatten().flatten().all(|s| { let b = bounds(s); (q[0] - q[0].clamp(b[0], b[2])).hypot(q[1] - q[1].clamp(b[1], b[3])) >= r + web });
    let edge = (2.0 * t).max(8.0);
    let (lo, mut hi) = (0.12 * h + 10.0, h - edge);
    let r = o.hole.max(tool) / 2.0;
    // so viele nebeneinander, wie die Form an dieser Stelle breit ist; abwechselnd mittig und versetzt
    let line = |y: f64, odd: bool| -> Vec<XY> {
        let n = ((o.w / 2.0) / o.pitch).ceil() as i64 + 1;
        (-n..=n).map(|k| [(k as f64 + if odd { 0.5 } else { 0.0 }) * o.pitch, y]).filter(|q| gap(&ring, *q) >= r + edge * 0.75 && keep(*q, r)).collect()
    };
    // unter einem Bogen oder einer Spitze beginnt die erste Reihe dort, wo mindestens drei Löcher Platz haben
    if o.hang != "bars" {
        while hi > 0.6 * h && line(hi, false).len() < 3 {
            hi -= 1.0;
        }
    }
    let rows = ((hi - lo) / o.drop + 1e-9).floor() as usize + 1;
    let mut more: Vec<Multi> = vec![];
    let mut places = 0;
    if o.hang == "bars" {
        // waagerechte Fenster; dazwischen bleiben Stege, an denen Haken hängen
        let bar = (1.6 * t).max(6.0);
        let inner = crate::polyoffset::offset_polygon(&ring, -edge.max(1.6 * t), 0.02);
        let solid: Vec<Multi> = inner.into_iter().map(area_of).collect();
        let Some(first) = solid.first() else { return small() };
        let shy: Vec<Multi> = holes.iter().flatten().flatten().map(|s| { let b = bounds(s); rect(b[0] - web, b[1] - web, b[2] + web, b[3] + web) }).collect();
        for i in 0..rows {
            let y1 = hi - i as f64 * o.drop;
            let y0 = (y1 - o.drop + bar).max(lo - 4.0);
            if y1 - y0 < 8.0f64.max(tool + 1.0) {
                continue;
            }
            let band = crate::polyclip::run(crate::polyclip::Op::Intersection, &[first.clone(), rect(-o.w, y0, o.w, y1)])?;
            // die Schlitze der Stützen machen das Fenster schmaler
            for p in cut(band, &shy)? {
                let q = tidy(soften(&p[0], (tool / 2.0).max(1.5), 0.0));
                let b = bounds(&q);
                if q.len() > 2 && b[2] - b[0] >= 25.0 && b[3] - b[1] >= 7.0 {
                    more.push(area_of(q));
                    places += 1;
                }
            }
        }
    } else {
        for i in 0..rows {
            let list = line(hi - i as f64 * o.drop, i % 2 == 1);
            places += list.len();
            more.extend(list.into_iter().map(|q| area_of(circle(q, r))));
        }
    }
    if places == 0 {
        return small();
    }
    holes.extend(more);
    let back = with_tenons(area_of(ring), &tenons([-o.w / 2.0, 0.0], [o.w / 2.0, 0.0], &pegs.iter().map(|q| [q[0] + o.w / 2.0, q[1] + o.w / 2.0]).collect::<Vec<_>>(), t), tool)?;
    let back = plate(back, &holes)?;
    // Stütze: x nach hinten, y nach oben; Zapfen vorn in die Tafel und unten in den Boden
    let d = behind - 6.0;
    let foot = tabs(d, 60.0, t);
    let tri = soften(&[[0.0, 0.0], [d, 0.0], [d, 8.0], [(1.2 * t).max(8.0), sh], [0.0, sh]], 2.0, 0.0);
    // die Kante an der Tafel und am Boden bleibt gerade
    let tri = union(area_of(tidy(tri)), &[rect(0.0, 0.0, d - 3.0, 4.0), rect(0.0, 0.0, 4.0, sh - 3.0)])?;
    let mut q = tenons([0.0, 0.0], [d, 0.0], &foot, t);
    q.extend(tenons([0.0, sh], [0.0, 0.0], &up.iter().map(|q| [sh - 4.0 - q[1], sh - 4.0 - q[0]]).collect::<Vec<_>>(), t));
    let strut = with_tenons(tri, &q, tool)?;
    let bw = o.w + 12.0;
    let mut slots = mortises([0.0, front + t / 2.0], false, &pegs, t, o.play, tool);
    for x in [sx, -sx] {
        slots.extend(mortises([x, front + t], true, &foot, t, o.play, tool));
    }
    let floor = plate(area_of(round_rect(-bw / 2.0, 0.0, bw / 2.0, o.base, 8.0)), &slots)?;
    let pieces = vec![
        Piece::new("jwlBoard", back, vec![Place::front([0.0, front + t, t])]),
        Piece::new("base", floor, vec![Place::flat([0.0; 3])]),
        Piece::new("jwlStrut", strut, [sx, -sx].map(|x| Place::side([x - t / 2.0, front + t, t])).to_vec()),
    ];
    Ok(Stand { pieces, text: Some((1, [-bw / 2.0 + 10.0, 5.0, bw / 2.0 - 10.0, front - 5.0])), size: [bw, o.base, o.h], places })
}

// ------------------------------------------------------------------ Büste

/// rechte Hälfte der Büste: x in Anteilen der halben Breite, y in Anteilen der Höhe
const BUST: [(f64, f64, bool); 15] = [
    (0.000, 0.000, true),
    (0.760, 0.000, true),
    (0.800, 0.120, false),
    (0.880, 0.270, false),
    (0.965, 0.410, false),
    (1.000, 0.515, false),
    (0.955, 0.595, false),
    (0.780, 0.655, false),
    (0.550, 0.700, false),
    (0.390, 0.745, false),
    (0.315, 0.805, false),
    (0.295, 0.880, false),
    (0.290, 0.960, false),
    (0.240, 0.995, false),
    (0.000, 1.000, false),
];
fn bust(o: &Opts) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let (s, c) = o.lean.to_radians().sin_cos();
    // die Platte ist so lang, dass sie geneigt die Höhe erreicht
    let h = (o.h - s * t) / c;
    let outline: Vec<XY> = smooth_half(&BUST, 14).into_iter().map(|q| [q[0] * o.w / 2.0, q[1] * h]).collect();
    let ring = tidy(soften(&outline, 2.0, 2.0));
    let mut holes = vec![];
    // Kerben am Hals: die Kette rutscht nicht
    let nw = 2.4f64.max(tool);
    for i in 0..o.notches {
        let y = (0.925 - 0.045 * i as f64) * h;
        // Rand des Halses auf dieser Höhe
        let Some(x) = (0..4000).map(|k| o.w / 2.0 * (1.0 - k as f64 / 4000.0)).find(|x| gap(&ring, [*x, y]) >= 0.0) else { continue };
        // Schlitz mit rundem Ende
        let deep = nw * 1.2;
        for m in [1.0, -1.0] {
            let bow = (0..=12).map(|k| (k as f64 / 12.0 + 0.5) * std::f64::consts::PI).map(|a| [m * (x - deep + nw / 2.0 + nw / 2.0 * a.cos()), y + nw / 2.0 * a.sin()]);
            holes.push(area_of(bow.chain([[m * (x + 3.0), y - nw / 2.0], [m * (x + 3.0), y + nw / 2.0]]).collect()));
        }
    }
    let (s0, s1) = (0.24 * h, 0.62 * h);
    let up = tabs(s1 - s0, 60.0, t);
    let neck = 0.29 * o.w / 2.0;
    if neck < 1.5 * t + 6.0 || o.w < 90.0 || h < 120.0 {
        return small();
    }
    holes.extend(mortises([0.0, s0], true, &up, t, o.play, tool));
    let front = plate(area_of(ring), &holes)?;
    if front.len() != 1 {
        return small();
    }
    // Stütze: x nach hinten, y nach oben. Die lange Seite liegt an der Büste an
    let at = |l: f64| [l * s, l * c];
    let deep = (o.base).max(0.2 * h);
    let foot = [at(s1)[0] + deep, 0.0];
    let fw = (3.0 * t).max(14.0);
    let raw = vec![at(0.05 * h), [at(0.05 * h)[0] + fw * 0.8, at(0.05 * h)[1]], [at(0.05 * h)[0] + fw * 0.9, at(0.05 * h)[1] + 0.09 * h], [foot[0] - fw, 0.09 * h], [foot[0] - fw, 0.0], foot, [foot[0], 0.05 * h], [at(s1)[0] + fw, at(s1)[1] - 4.0], at(s1)];
    let strut = tidy(soften(&raw, 3.0, 6.0f64.max(tool / 2.0)));
    // die Kante an der Büste bleibt gerade
    let n = [c, -s];
    let strip = area_of(vec![at(0.05 * h + 4.0), at(s1 - 4.0), [at(s1 - 4.0)[0] + n[0] * 6.0, at(s1 - 4.0)[1] + n[1] * 6.0], [at(0.05 * h + 4.0)[0] + n[0] * 6.0, at(0.05 * h + 4.0)[1] + n[1] * 6.0]]);
    let strut = union(area_of(strut), &[strip])?;
    let q = tenons(at(s1), at(s0), &up.iter().map(|q| [s1 - s0 - q[1], s1 - s0 - q[0]]).collect::<Vec<_>>(), t);
    let strut = with_tenons(strut, &q, tool)?;
    let pieces = vec![
        Piece::new("jwlBust", front, vec![Place { o: [0.0; 3], u: [1.0, 0.0, 0.0], v: [0.0, s, c] }]),
        Piece::new("jwlStrut", strut, vec![Place::side([-t / 2.0, 0.0, 0.0])]),
    ];
    let half = 0.55 * o.w / 2.0;
    Ok(Stand { pieces, text: Some((0, [-half, 6.0, half, 0.19 * h])), size: [o.w, foot[0].max(h * s) + c * t, o.h], places: 2 * o.notches })
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    let (w, h, base) = match kind {
        "board" => (200.0, 220.0, 90.0),
        "bust" => (200.0, 240.0, 60.0),
        _ => (180.0, 240.0, 120.0),
    };
    let tile = crate::boxpattern::tile("heart").unwrap();
    Opts { kind: kind.into(), w, h, base, levels: 3, top: "arch".into(), hang: "holes".into(), pitch: 20.0, drop: 40.0, hole: 2.0, lean: 12.0, notches: 3, tile, t: 4.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    #[test]
    fn every_stand_goes_together() {
        for kind in KINDS {
            for (i, (k, t, tool)) in [(1.0, 4.0, 0.0), (0.9, 3.0, 0.0), (1.3, 6.0, 3.0), (1.5, 5.0, 3.0)].into_iter().enumerate() {
                for hang in HANGS {
                    let d = defaults(kind);
                    let tile = ["heart", "star", "butterfly", ""][i];
                    let o = Opts { w: d.w * k, h: d.h * k, base: d.base * k, levels: 2 + i, top: crate::motifs::TOPS[i % 3].into(), hang: hang.into(), t, tool, tile: crate::boxpattern::tile(tile).unwrap_or_default(), ..d };
                    let name = format!("{kind} {hang} {t} {tile}");
                    let s = stand(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                        assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                    }
                    if let Some((i, q)) = s.text {
                        assert!((0..=20).all(|k| (0..=5).all(|j| inside(&s.pieces[i].area, q[0] + (q[2] - q[0]) * k as f64 / 20.0, q[1] + (q[3] - q[1]) * j as f64 / 5.0))), "{name}: {q:?}");
                    }
                    assert!(s.places >= 6 || o.kind == "board" && s.places >= 3, "{name}: {}", s.places);
                    // die Höhe stimmt, und alles steht auf dem Tisch
                    let z: Vec<f64> = s.pieces.iter().flat_map(|p| p.at.iter().flat_map(|a| p.area[0][0].iter().flat_map(|q| [a.at(q[0], q[1], 0.0)[2], a.at(q[0], q[1], t)[2]]).collect::<Vec<_>>())).collect();
                    let (lo, hi) = z.iter().fold((f64::MAX, f64::MIN), |b, z| (b.0.min(*z), b.1.max(*z)));
                    assert!(lo.abs() < 0.1 && (hi - o.h).abs() < 0.6, "{name}: {lo} {hi} {}", o.h);
                }
            }
        }
        assert!(stand(&Opts { base: 50.0, ..defaults("tree") }).is_err());
        assert!(stand(&Opts { base: 40.0, ..defaults("board") }).is_err());
        assert!(stand(&Opts { w: 60.0, ..defaults("bust") }).is_err());
    }

    /// von Hand: die Löcher einer flachen Tafel 200 breit, 20 Abstand; und die Büste kippt nicht
    #[test]
    fn holes_and_balance_by_hand() {
        let o = Opts { top: "flat".into(), ..defaults("board") };
        let s = stand(&o).unwrap();
        // oberste Reihe 8 mm unter der Kante (216 − 8): dort ist die Tafel gerundet, außen fallen Löcher weg
        let y: Vec<f64> = s.pieces[0].area[0].iter().skip(1).filter(|r| r.len() > 12).map(|r| (bounds(r)[1] + bounds(r)[3]) / 2.0).collect();
        assert!(y.iter().any(|y| (y - 208.0).abs() < 1e-6) && y.iter().all(|y| ((208.0 - y) / 40.0).fract() < 1e-6));
        assert_eq!(y.len(), s.places);
        let b = stand(&defaults("bust")).unwrap();
        // Schwerpunkt der Platte in y muss hinter der Vorderkante und vor dem Fuß liegen
        let (mut m, mut n) = (0.0, 0.0);
        for i in 0..100 {
            for j in 0..100 {
                let q = [-100.0 + 2.0 * i as f64, 2.45 * j as f64];
                if inside(&b.pieces[0].area, q[0], q[1]) {
                    (m, n) = (m + b.pieces[0].at[0].at(q[0], q[1], 2.0)[1], n + 1.0);
                }
            }
        }
        assert!(m / n > 8.0 && m / n < 60.0, "{}", m / n);
    }
}
