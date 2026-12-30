//! MURMELBAHN in zwei Arten: `zigzag` = schräge Leisten zwischen zwei Platten, die Murmel fällt am Ende auf die nächste; `curve` = eine
//! geschwungene Rinne in Lagen zwischen zwei Platten. Durch einen Schlitz vorn sieht man die Murmel, er ist enger als sie.
//! Vorn ist y = 0, unten z = 0; die Bahn beginnt oben offen und endet rechts in einer Ablage auf dem Sockel.
use crate::flatkit::{area_of, circle, cut, rect, ribbon, round_rect, slot, turned, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;
use std::f64::consts::PI;

#[cfg(test)]
pub const KINDS: [&str; 2] = ["zigzag", "curve"];
/// Form der Rückwand über der Bahn
pub use crate::motifs::TOPS;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Durchmesser der Murmel
    pub ball: f64,
    /// Breite der Platten
    pub w: f64,
    /// Zahl der Bahnen übereinander und ihr Gefälle in Grad
    pub n: usize,
    pub slope: f64,
    /// Schlitz vorn; ohne ihn ist die Vorderseite aus klarem Material gedacht
    pub slit: bool,
    /// so hoch steht die Rückwand über, 0 = gleich hoch; ihre Form
    pub head: f64,
    pub top: String,
    /// Länge der Ablage
    pub tray: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Run {
    pub pieces: Vec<Piece>,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    /// Feld für Text und Motive auf der Rückwand: Teil und Rechteck
    pub text: Option<(usize, [f64; 4])>,
    /// Weite der Rinne und des Schlitzes
    pub lane: f64,
    pub slit: f64,
    /// Länge des Wegs
    pub way: f64,
}

/// Luft neben der Murmel
const AIR: f64 = 2.5;

pub fn marble(o: &Opts) -> Result<Run, String> {
    if o.w < least_wide(o) - 1e-6 {
        return Err("narrow".into());
    }
    if o.kind == "curve" { curve(o) } else { zigzag(o) }
}
/// kleinste Breite der Platten
pub fn least_wide(o: &Opts) -> f64 {
    if o.kind == "curve" {
        let (lane, web) = (o.ball + AIR, (2.0 * o.t).max(8.0));
        2.0 * web + lane + lane + web + 2.0 * o.ball
    } else {
        2.0 * ((1.2 * o.t).max(6.0) + o.t) + 4.4 * o.ball
    }
}
/// Schlitz so hoch, dass die Murmel nicht hindurchpasst und unter ihm noch `web` Holz bleibt
fn slit_of(o: &Opts) -> f64 {
    let s = o.ball - 2.0 * (0.22 * o.ball).max(3.0);
    if o.slit && s >= o.tool.max(3.0) { s } else { 0.0 }
}
/// Umriss der Rückwand: gerade bis `h`, darüber der Aufsatz; dazu das Rechteck darin für einen Text
fn wall(o: &Opts, h: f64) -> (Multi, Option<[f64; 4]>) {
    let (w, r) = (o.w, o.w / 2.0);
    if o.head < 5.0 {
        return (rect(0.0, 0.0, w, h), None);
    }
    let mut p: Vec<XY> = vec![[0.0, 0.0], [w, 0.0]];
    if let Some(e) = crate::motifs::ridge(&o.top, w, o.head) {
        p.extend(e.into_iter().map(|q| [q[0] + r, q[1] + h]));
        // Text dort, wo der Aufsatz breit genug ist; er darf ein Stück in die Wand darunter reichen
        let up: Vec<XY> = p[2..].iter().copied().chain([[0.0, h - 0.1 * o.head], [w, h - 0.1 * o.head]]).collect();
        let field = crate::contours::field(&up, 3.0, 0.08 * o.head);
        return (area_of(p), field);
    }
    let (half, low, high) = match o.top.as_str() {
        "house" => {
            p.extend([[w, h], [r, h + o.head], [0.0, h]]);
            (0.4 * r, 0.06, 0.56)
        }
        "flat" => {
            p.extend(round_rect(0.0, 0.0, w, h + o.head, (0.4 * o.head).min(20.0)).into_iter().filter(|q| q[1] > h));
            (r - (0.12 * o.head).max(4.0), 0.12, 0.86)
        }
        _ => {
            p.extend((0..=72).map(|i| PI * i as f64 / 72.0).map(|a| [r + r * a.cos(), h + o.head * a.sin()]));
            (0.62 * r, 0.08, 0.74)
        }
    };
    (area_of(p), Some([r - half, h + low * o.head, r + half, h + high * o.head]))
}
/// Sockel mit Ablage rechts: Platten stehen bei x = 0 … w, y = 0 … deep; liefert Teile und die Zapfen der Platten unten
fn base(o: &Opts, deep: f64, tall: f64) -> Result<(Vec<Piece>, Vec<Multi>, [f64; 2]), String> {
    let (t, w) = (o.t, o.w);
    let edge = 6.0f64.max(t);
    // tief genug, dass die Bahn nicht umkippt
    let depth = (deep + 2.0 * edge).max(0.36 * tall);
    let y0 = (deep - depth) / 2.0;
    let long = w + o.tray + t;
    let at = tabs(w, 90.0, t);
    let (rim, rh) = (tabs(o.tray, 60.0, t), (0.75 * o.ball).max(8.0));
    let stop = tabs(deep, 60.0, t);
    let mut cuts: Vec<Multi> = vec![];
    for y in [t / 2.0, deep - t / 2.0] {
        cuts.extend(mortises([0.0, y], false, &at, t, o.play, o.tool));
        cuts.extend(mortises([w, y], false, &rim, t, o.play, o.tool));
    }
    cuts.extend(mortises([w + o.tray + t / 2.0, 0.0], true, &stop, t, o.play, o.tool));
    let body = area_of(round_rect(-edge, y0, long + edge, y0 + depth, (0.12 * depth).min(10.0)));
    let strip = |l: f64, at: &[XY]| with_tenons(rect(0.0, 0.0, l, rh), &tenons([0.0, 0.0], [l, 0.0], at, t), o.tool);
    Ok((
        vec![
            Piece::new("marbleBase", plate(body, &cuts)?, vec![Place::flat([0.0; 3])]),
            Piece::new("marbleRim", strip(o.tray, &rim)?, vec![Place::front([w, t, t]), Place::front([w, deep, t])]),
            Piece::new("marbleStop", strip(deep, &stop)?, vec![Place::side([w + o.tray, 0.0, t])]),
        ],
        tenons([0.0, 0.0], [w, 0.0], &at, t),
        [long + 2.0 * edge, depth],
    ))
}
fn zigzag(o: &Opts) -> Result<Run, String> {
    let (t, d, n, tool) = (o.t, o.ball, o.n.clamp(1, 14), o.tool);
    let a = o.slope.clamp(0.5, 30.0).to_radians();
    let (s, c, tan) = (a.sin(), a.cos(), a.tan());
    let deep = d + AIR;
    // Rand der Platten neben den Wänden, dann die Wand, dann der Lauf von x0 bis x1
    let m = (1.2 * t).max(6.0);
    let (x0, x1) = (m + t, o.w - m - t);
    let wide = x1 - x0;
    // Lücke am Ende einer Leiste und freie Höhe darunter
    let (gap, free) = (1.4 * d, 1.35 * d);
    let run = wide - gap;
    let pitch = free + t / c + (run - gap) * tan;
    // Höhe der Leiste an der Stelle, an der sie an der Wand beginnt (Oberseite); die letzte läuft rechts hinaus
    let long = o.w - x0;
    let last = long * tan + t / c + (1.2 * t).max(4.0);
    let start = |i: usize| last + (n - 1 - i) as f64 * pitch;
    let h = start(0) + 1.7 * d;
    let slit = slit_of(o);
    let (mut holes, mut slits): (Vec<Multi>, Vec<Multi>) = (vec![], vec![]);
    let mut pieces: Vec<Piece> = vec![];
    let mut way = 0.0;
    let ledge = |l: f64, at: &[XY]| -> Result<Multi, String> {
        let mut tn = tenons([0.0, 0.0], [l, 0.0], at, t);
        tn.extend(tenons([l, deep], [0.0, deep], &at.iter().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(rect(0.0, 0.0, l, deep), &tn, tool)
    };
    // Leisten: u läuft bergab, die Oberseite geht durch (Wand, start)
    let mut short: Vec<Place> = vec![];
    for i in 0..n {
        let right = (n - 1 - i) % 2 == 0;
        let l = if i + 1 == n { long / c - t * s / c } else { (run - t * s) / c };
        let sign = if right { 1.0 } else { -1.0 };
        let from = if right { x0 } else { x1 };
        // die untere Ecke berührt die Wand, die obere steht t·sin davor
        let top = [from + sign * t * s, start(i) - t * s * tan];
        let under = [top[0] - sign * s * t, top[1] - c * t];
        let place = if right { Place { o: [under[0], t, t + under[1]], u: [c, 0.0, -s], v: [0.0, 1.0, 0.0] } } else { Place { o: [under[0], t + deep, t + under[1]], u: [-c, 0.0, -s], v: [0.0, -1.0, 0.0] } };
        let at = tabs(l, 80.0, t);
        // Löcher in den Platten: im Raster der Leiste, dann gedreht
        let (turn, p) = (if right { -a } else { a }, o.play / 2.0);
        for q in &at {
            let (u0, u1) = if right { (q[0], q[1]) } else { (-q[1], -q[0]) };
            holes.push(area_of(turned(slot(u0 - p, -p, u1 + p, t + p, tool, [true; 4]), turn, under)));
        }
        if slit > 0.0 {
            // auf Höhe der Murmelmitte, vor dem Ende der Leiste ist Schluss
            let (z0, e) = (t + d / 2.0 - slit / 2.0, if i + 1 == n { l - (x0 - m) / 2.0 - m } else { l + 0.15 * d });
            let (u0, u1) = (0.35 * d, e);
            let (u0, u1) = if right { (u0, u1) } else { (-u1, -u0) };
            slits.push(area_of(turned(round_rect(u0, z0, u1, z0 + slit, slit / 2.0 - 0.01), turn, under)));
        }
        way += l;
        if i + 1 == n {
            pieces.push(Piece::new("marbleLedge", ledge(l, &at)?, vec![place]));
        } else {
            short.push(place);
        }
    }
    if !short.is_empty() {
        let l = (run - t * s) / c;
        pieces.push(Piece::new("marbleLedge", ledge(l, &tabs(l, 80.0, t))?, short));
    }
    // Wände: links ganz, rechts mit Platz für den Auslauf
    let out = last - (x1 - x0) * tan + 1.4 * d;
    for (x, z0) in [(m, 0.0), (x1, out)] {
        let l = h - z0;
        let at = tabs(l, 90.0, t);
        for q in &at {
            let p = o.play / 2.0;
            holes.push(area_of(slot(x - p, z0 + q[0] - p, x + t + p, z0 + q[1] + p, tool, [true; 4])));
        }
        let mut tn = tenons([deep, 0.0], [deep, l], &at, t);
        tn.extend(tenons([0.0, l], [0.0, 0.0], &at.iter().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>(), t));
        pieces.push(Piece::new("marbleWall", with_tenons(rect(0.0, 0.0, deep, l), &tn, tool)?, vec![Place::side([x, t, t + z0])]));
    }
    finish(o, deep, h, holes, slits, pieces, slit, d + AIR, way)
}
/// Platten vorn und hinten, Sockel, Ablage
#[allow(clippy::too_many_arguments)]
fn finish(o: &Opts, deep: f64, h: f64, holes: Vec<Multi>, slits: Vec<Multi>, inner: Vec<Piece>, slit: f64, lane: f64, way: f64) -> Result<Run, String> {
    let t = o.t;
    let all = deep + 2.0 * t;
    let (feet, down, size) = base(o, all, h + o.head)?;
    let (back, text) = wall(o, h);
    let back = plate(with_tenons(back, &down, o.tool)?, &holes)?;
    let mut cuts = holes;
    cuts.extend(slits);
    let front = plate(with_tenons(rect(0.0, 0.0, o.w, h), &down, o.tool)?, &cuts)?;
    let mut pieces = vec![Piece::new("marbleBack", back, vec![Place::front([0.0, all, t])]), Piece::new("marbleFront", front, vec![Place::front([0.0, t, t])])];
    pieces.extend(inner);
    pieces.extend(feet);
    let head = if o.head < 5.0 { 0.0 } else { o.head };
    Ok(Run { pieces, size: [size[0], size[1], t + h + head], text: text.map(|q| (0, q)), lane, slit, way })
}
/// Mittellinie der Rinne für `curve`, von oben nach unten: Punkte und wo jede Bahn beginnt. Oben ist z = 0
fn serpent(n: usize, a: f64, r: f64, x0: f64, x1: f64) -> Vec<XY> {
    let mut p: Vec<XY> = vec![];
    // Bogen um c von Winkel w0 nach w1
    let arc = |p: &mut Vec<XY>, c: XY, w0: f64, w1: f64| {
        let k = ((w1 - w0).abs() / 0.06).ceil() as usize;
        p.extend((0..=k).map(|i| w0 + (w1 - w0) * i as f64 / k as f64).map(|w| [c[0] + r * w.cos(), c[1] + r * w.sin()]));
    };
    let right = |i: usize| (n - 1 - i) % 2 == 0;
    // Bahnen laufen zwischen den Bögen
    let (xa, xb) = (x0 + r - r * a.sin(), x1 - r + r * a.sin());
    let mut z;
    if right(0) {
        // von oben kommend nach rechts: Mitte rechts daneben
        arc(&mut p, [x0 + r, 0.0], PI, 1.5 * PI - a);
        z = -r * a.cos();
    } else {
        arc(&mut p, [x1 - r, 0.0], 0.0, -PI / 2.0 + a);
        z = -r * a.cos();
    }
    for i in 0..n {
        z -= (xb - xa) * a.tan();
        if i + 1 == n {
            p.push([xb, z]);
            break;
        }
        let c = [if right(i) { x1 - r } else { x0 + r }, z - r * a.cos()];
        if right(i) { arc(&mut p, c, PI / 2.0 - a, a - PI / 2.0) } else { arc(&mut p, c, PI / 2.0 + a, 1.5 * PI - a) }
        z -= 2.0 * r * a.cos();
    }
    p
}
fn curve(o: &Opts) -> Result<Run, String> {
    let (t, d, n) = (o.t, o.ball, o.n.clamp(1, 14));
    let a = o.slope.clamp(0.5, 30.0).to_radians();
    let lane = d + AIR;
    let web = (2.0 * t).max(8.0);
    let r = (lane + web) / 2.0;
    let side = web + lane / 2.0;
    let (x0, x1) = (side, o.w - side);
    let mut p = serpent(n, a, r, x0, x1);
    // unten: der Boden der Rinne kommt am rechten Rand 1,5 Dicken über dem Sockel an
    let end = p[p.len() - 1];
    let out = end[1] - (o.w - end[0]) * a.tan();
    let lift = (1.5 * t).max(6.0) + lane / 2.0 / a.cos() - out;
    p.iter_mut().for_each(|q| q[1] += lift);
    let h = p[0][1] + 0.6 * d;
    let way = p.windows(2).map(|q| (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])).sum::<f64>() + o.w - end[0];
    let slit = slit_of(o);
    let mut line = vec![[p[0][0], h + 5.0]];
    line.extend(p.iter().copied());
    line.push([o.w + 5.0, end[1] + lift - (o.w + 5.0 - end[0]) * a.tan()]);
    let both = cut(rect(0.0, 0.0, o.w, h), &[ribbon(&line, lane)])?;
    let layers = ((d + 1.0) / t).ceil().max(1.0) as usize;
    let at = |i: usize| Place::front([0.0, t + (i + 1) as f64 * t, t]);
    let mut inner = vec![];
    for q in both {
        // unten links die eine Hälfte, oben rechts die andere
        let left = q[0].iter().any(|v| v[0].abs() < 1e-6 && v[1].abs() < 1e-6);
        inner.push(Piece::new(if left { "marbleLeft" } else { "marbleRight" }, vec![q], (0..layers).map(at).collect()));
    }
    let mut slits = vec![];
    if slit > 0.0 {
        // nicht bis an den Rand: oben beginnt er im ersten Bogen, rechts bleibt ein Steg
        let k = p.iter().position(|q| h - q[1] > slit / 2.0 + (1.5 * t).max(6.0)).unwrap_or(0);
        let mut s: Vec<XY> = p[k..].to_vec();
        let x = o.w - web - slit / 2.0;
        if x > end[0] {
            s.push([x, end[1] + lift - (x - end[0]) * a.tan()]);
        }
        let ends = [s[0], s[s.len() - 1]].map(|q| area_of(circle(q, slit / 2.0)));
        slits.push(union(ribbon(&s, slit), &ends)?);
    }
    finish(o, layers as f64 * t, h, vec![], slits, inner, slit, lane, way)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { kind: "zigzag".into(), ball: 16.0, w: 220.0, n: 4, slope: 6.0, slit: true, head: 40.0, top: "arch".into(), tray: 50.0, t: 4.0, play: 0.15, tool: 0.0 }
    }
    fn cases() -> Vec<Opts> {
        let mut out = vec![];
        for kind in KINDS {
            for top in TOPS {
                for (ball, w, n, slope, head, tray, t, tool) in [(16.0, 220.0, 4, 6.0, 40.0, 50.0, 4.0, 0.0), (14.0, 180.0, 1, 3.0, 0.0, 40.0, 3.0, 0.0), (25.0, 400.0, 7, 10.0, 80.0, 90.0, 6.0, 3.0), (16.0, 300.0, 6, 15.0, 30.0, 60.0, 5.0, 2.0), (12.0, 0.0, 3, 8.0, 20.0, 40.0, 3.0, 0.0)] {
                    // 0 = so schmal wie möglich
                    let w = if w > 0.0 { w } else { least_wide(&Opts { kind: kind.into(), ball, t, ..defaults() }) };
                    out.push(Opts { kind: kind.into(), top: top.into(), ball, w, n, slope, head, tray, t, tool, ..defaults() });
                }
            }
        }
        out
    }
    #[test]
    fn every_run_goes_together() {
        for o in cases() {
            let r = marble(&o).unwrap();
            let name = format!("{} {} {} {}", o.kind, o.top, o.ball, o.n);
            assert_eq!(clash(&r.pieces, o.t, 0.03), None, "{name}");
            for p in &r.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
            }
            assert!(r.slit < 0.75 * o.ball && r.slit > 5.0, "{name}: {}", r.slit);
            if let Some((i, q)) = r.text {
                assert!(r.pieces[i].name == "marbleBack" && [[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&r.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
            }
        }
    }
    /// die Murmel (Kreis in der Ebene der Platten) kommt durch: Sie wird an jeder Stelle der Mittellinie gegen alle Leisten und Wände
    /// geprüft. Von Hand gefunden wird so auch eine zu enge Lücke
    #[test]
    fn the_marble_gets_through() {
        for o in cases() {
            let r = marble(&o).unwrap();
            let name = format!("{} {} {}", o.kind, o.ball, o.n);
            let rad = o.ball / 2.0;
            // alles, was zwischen den Platten steht, als Umriss in x und z
            let mut solid: Vec<Vec<XY>> = vec![];
            for p in r.pieces.iter().filter(|p| ["marbleLedge", "marbleWall", "marbleLeft", "marbleRight"].contains(&p.name)) {
                let b = span(&p.area);
                for at in p.at.iter().take(if o.kind == "curve" { 1 } else { 99 }) {
                    if o.kind == "curve" {
                        solid.push(p.area[0][0].iter().map(|q| { let w = at.at(q[0], q[1], 0.0); [w[0], w[2]] }).collect());
                    } else {
                        let (x0, x1) = if p.name == "marbleWall" { (b[1], b[3]) } else { (b[0], b[2]) };
                        solid.push([[x0, 0.0], [x1, 0.0], [x1, o.t], [x0, o.t]].map(|q| { let w = if p.name == "marbleWall" { at.at(0.0, q[0], q[1]) } else { at.at(q[0], 0.0, q[1]) }; [w[0], w[2]] }).to_vec());
                    }
                }
            }
            let free = |c: XY| solid.iter().map(|s| -crate::motifs::gap(s, c)).fold(f64::MAX, f64::min);
            // füllen von oben: Raster 1 mm, nur Stellen, an denen die Murmel Platz hat, nie bergauf
            let (nx, nz) = (o.w as usize + 1, r.size[2] as usize);
            let ok: Vec<bool> = (0..nx * nz).map(|k| free([(k % nx) as f64, (k / nx) as f64]) > rad + 0.2).collect();
            let mut seen = vec![false; nx * nz];
            let mut todo: Vec<usize> = (0..nx).map(|x| (nz - 1) * nx + x).filter(|k| ok[*k]).collect();
            let mut low = f64::MAX;
            while let Some(k) = todo.pop() {
                if std::mem::replace(&mut seen[k], true) {
                    continue;
                }
                let (x, z) = (k % nx, k / nx);
                if x + 1 == nx && z > 0 {
                    low = low.min(z as f64);
                }
                for (dx, dz) in [(1i64, 0i64), (-1, 0), (0, -1), (1, -1), (-1, -1)] {
                    let (a, b) = (x as i64 + dx, z as i64 + dz);
                    if a >= 0 && b >= 0 && (a as usize) < nx && ok[b as usize * nx + a as usize] {
                        todo.push(b as usize * nx + a as usize);
                    }
                }
            }
            // rechts unten kommt sie heraus, knapp über dem Sockel
            assert!(low < o.t + 1.5 * o.t.max(4.0) + o.ball + 4.0, "{name}: {low}");
        }
    }
    /// von Hand: Sockel 6 + 220 + 50 + 4 + 6 = 286 lang; Rinne 16 + 2,5
    #[test]
    fn sizes_by_hand() {
        for kind in KINDS {
            let r = marble(&Opts { kind: kind.into(), ..defaults() }).unwrap();
            assert_eq!((r.size[0], r.lane), (286.0, 18.5));
            assert!(r.size[2] < 295.0 && r.size[2] > 150.0, "{kind}: {:?}", r.size);
            assert!(r.way > 4.0 * 150.0, "{kind}: {}", r.way);
        }
        // 16 mm Murmel, 4 mm Material: fünf Lagen
        let r = marble(&Opts { kind: "curve".into(), ..defaults() }).unwrap();
        assert_eq!(r.pieces.iter().find(|p| p.name == "marbleLeft").unwrap().at.len(), 5);
        assert_eq!(marble(&Opts { w: 60.0, ..defaults() }).unwrap_err(), "narrow");
    }
}
