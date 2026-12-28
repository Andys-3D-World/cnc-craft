//! KNOBELSPIELE: Legespiele mit Rahmen (Tangram, Herz, T-Puzzle, Kreuz und Dreieck zum Umlegen in ein Quadrat, Pentominos, Sechslinge
//! aus Dreiecken) und der Turm von Hanoi. Die Formen sind alte, freie Spiele, gerechnet aus ihren Maßen; das Herz ist selbst geteilt. Jedes Teil ist rundum etwas kleiner als sein Platz, und seine Ecken sind so
//! rund, dass es auch in eine gefräste Ecke passt.
use crate::flatkit::{area_of, circle, cut, round_rect, soften, tidy, union, XY};
use crate::kit::{Piece, Place, V3};
use crate::motifs::bounds;
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;

pub const KINDS: [&str; 8] = ["tangram", "heart", "tpuzzle", "cross", "triangle", "pentomino", "hexiamond", "hanoi"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Legespiel: lange Seite des Spielfelds; Turm: größte Scheibe
    pub size: f64,
    /// Rand des Rahmens
    pub rim: f64,
    /// Rahmen und Boden, sonst nur die Teile
    pub tray: bool,
    /// Lösung in den Boden geritzt
    pub hint: bool,
    /// Turm: Zahl der Scheiben und Rundholz
    pub discs: usize,
    pub rod: f64,
    pub t: f64,
    /// Spiel zwischen den Teilen
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Text
    pub text: Option<(usize, [f64; 4])>,
    /// Rundhölzer: Mitte, Länge; sie stecken in der oberen Platte
    pub rods: Vec<XY>,
    pub rod_len: f64,
    pub size: V3,
}

const PENTOMINO: [&str; 6] = ["TTTVVVZPPP", "ITNVZZZPPL", "ITNVZFLLLL", "INNWFFFXUU", "INWWFYXXXU", "IWWYYYYXUU"];
/// Raute aus 6 × 6 Zellen, jede aus zwei Dreiecken (unteres, oberes); oberste Reihe zuerst
const HEXIAMOND: [&str; 6] = ["GGGGGIIIIDDD", "CCKKKGIILDDD", "CCCCHKKKLLLL", "BFFFFHHHJJJL", "BBBEEFFHHJJJ", "BBEEEEAAAAAA"];

/// Farben der 3D-Ansicht
const TINTS: [[u8; 3]; 12] = [[214, 84, 74], [235, 160, 62], [240, 205, 84], [128, 178, 88], [66, 150, 120], [80, 168, 200], [70, 110, 185], [134, 98, 178], [200, 104, 158], [165, 116, 82], [225, 126, 104], [120, 134, 148]];

/// Teile und Spielfeld in Einheiten: die lange Seite ist 1
fn board(kind: &str) -> (Vec<Vec<XY>>, Vec<XY>) {
    let list = |l: &[&[XY]]| l.iter().map(|r| r.to_vec()).collect::<Vec<_>>();
    match kind {
        "tpuzzle" => {
            // T mit Balken 3 × 1 und Stiel 1 × 2, alle Schnitte unter 45°
            let l = list(&[
                &[[1.0, 0.0], [2.0, 0.0], [2.0, 1.6], [1.0, 0.6]],
                &[[0.0, 2.0], [0.5, 2.0], [1.5, 3.0], [0.0, 3.0]],
                &[[2.0, 2.0], [3.0, 2.0], [3.0, 3.0]],
                &[[0.5, 2.0], [1.0, 2.0], [1.0, 0.6], [2.0, 1.6], [2.0, 2.0], [3.0, 3.0], [1.5, 3.0]],
            ]);
            let field: Vec<XY> = vec![[1.0, 0.0], [2.0, 0.0], [2.0, 2.0], [3.0, 2.0], [3.0, 3.0], [0.0, 3.0], [0.0, 2.0], [1.0, 2.0]];
            let k = |r: Vec<XY>| r.into_iter().map(|q| [q[0] / 3.0, q[1] / 3.0]).collect::<Vec<_>>();
            (l.into_iter().map(k).collect(), k(field))
        }
        "heart" => {
            // Quadrat 2 × 2 auf der Spitze, an zwei Seiten je ein Halbkreis; alles um 45° gedreht
            let quarter = |c: XY, a: f64| {
                let mut r = vec![c];
                r.extend((0..=48).map(|i| (a + 90.0 * i as f64 / 48.0).to_radians()).map(|a| [c[0] + a.cos(), c[1] + a.sin()]));
                r
            };
            let half = |c: XY, a: f64| (1..=96).map(move |i| (a + 180.0 * i as f64 / 96.0).to_radians()).map(move |a| [c[0] + a.cos(), c[1] + a.sin()]);
            let mut l = list(&[
                &[[0.0, 0.0], [2.0, 0.0], [1.0, 1.0]],
                &[[0.0, 0.0], [1.0, 1.0], [0.0, 2.0]],
                &[[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]],
                &[[2.0, 0.0], [2.0, 1.0], [1.0, 1.0]],
                &[[1.0, 1.0], [1.0, 2.0], [0.0, 2.0]],
            ]);
            l.extend([quarter([2.0, 1.0], -90.0), quarter([2.0, 1.0], 0.0), quarter([1.0, 2.0], 0.0), quarter([1.0, 2.0], 90.0)]);
            let mut field: Vec<XY> = vec![[0.0, 0.0], [2.0, 0.0]];
            field.extend(half([2.0, 1.0], -90.0).chain(half([1.0, 2.0], 0.0)));
            let turn = |r: Vec<XY>| r.into_iter().map(|q| [q[0] - q[1], q[0] + q[1]]).collect::<Vec<_>>();
            let field = turn(field);
            let b = bounds(&field);
            let k = |r: Vec<XY>| r.into_iter().map(|q| [(q[0] - b[0]) / (b[2] - b[0]), (q[1] - b[1]) / (b[2] - b[0])]).collect::<Vec<_>>();
            (l.into_iter().map(|r| k(turn(r))).collect(), k(field))
        }
        "cross" => {
            // Kreuz aus fünf Quadraten, zwei Schnitte durch die Mitte: vier gleiche Teile, die auch ein Quadrat ergeben
            let part = |i: usize| {
                [[1.5, 1.5], [2.5, 2.0], [2.0, 2.0], [2.0, 3.0], [1.0, 3.0], [1.0, 2.5]].map(|q: XY| {
                    let v = [q[0] - 1.5, q[1] - 1.5];
                    let v = match i { 0 => v, 1 => [-v[1], v[0]], 2 => [-v[0], -v[1]], _ => [v[1], -v[0]] };
                    [(v[0] + 1.5) / 3.0, (v[1] + 1.5) / 3.0]
                }).to_vec()
            };
            let field = [[1, 0], [2, 0], [2, 1], [3, 1], [3, 2], [2, 2], [2, 3], [1, 3], [1, 2], [0, 2], [0, 1], [1, 1]].map(|q| [q[0] as f64 / 3.0, q[1] as f64 / 3.0]);
            ((0..4).map(part).collect(), field.to_vec())
        }
        "triangle" => {
            // Dudeneys Dreieck: vier Teile, die auch ein Quadrat ergeben; f, g auf der Grundseite, k und l Lote auf den langen Schnitt
            let h = 0.75f64.sqrt();
            let (d, e, b) = ([0.25, h / 2.0], [0.75, h / 2.0], [0.5, h]);
            let f = [0.75 - (h / 2.0 - h * h / 4.0).sqrt(), 0.0];
            let g = [f[0] + 0.5, 0.0];
            let foot = |p: XY| {
                let v = [e[0] - f[0], e[1] - f[1]];
                let s = ((p[0] - f[0]) * v[0] + (p[1] - f[1]) * v[1]) / (v[0] * v[0] + v[1] * v[1]);
                [f[0] + v[0] * s, f[1] + v[1] * s]
            };
            let (k, l) = (foot(d), foot(g));
            (list(&[&[[0.0, 0.0], f, k, d], &[d, k, e, b], &[f, g, l], &[g, [1.0, 0.0], e, l]]), vec![[0.0, 0.0], [1.0, 0.0], b])
        }
        "pentomino" => {
            let cell = |x: usize, y: usize| PENTOMINO[5 - y].as_bytes()[x];
            let square = |x: usize, y: usize| [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1]].map(|q| [q[0] as i32, q[1] as i32]).to_vec();
            let cells = (0..10).flat_map(|x| (0..6).map(move |y| (x, y))).map(|(x, y)| (cell(x, y), square(x, y))).collect();
            (outlines(cells).into_iter().map(|r| r.into_iter().map(|q| [q[0] as f64 / 10.0, q[1] as f64 / 10.0]).collect()).collect(), vec![[0.0, 0.0], [1.0, 0.0], [1.0, 0.6], [0.0, 0.6]])
        }
        "hexiamond" => {
            let mut cells = vec![];
            for y in 0..6i32 {
                for x in 0..6i32 {
                    let row = HEXIAMOND[5 - y as usize].as_bytes();
                    cells.push((row[2 * x as usize], vec![[x, y], [x + 1, y], [x, y + 1]]));
                    cells.push((row[2 * x as usize + 1], vec![[x + 1, y], [x + 1, y + 1], [x, y + 1]]));
                }
            }
            // schräges Gitter: die zweite Achse steht unter 60°; die Raute ist 9 Einheiten breit
            let at = |q: [i32; 2]| [(q[0] as f64 + 0.5 * q[1] as f64) / 9.0, 0.75f64.sqrt() * q[1] as f64 / 9.0];
            (outlines(cells).into_iter().map(|r| r.into_iter().map(at).collect()).collect(), [[0, 0], [6, 0], [6, 6], [0, 6]].map(at).to_vec())
        }
        _ => (
            list(&[
                &[[0.0, 0.0], [0.5, 0.5], [0.0, 1.0]],
                &[[0.0, 1.0], [0.5, 0.5], [1.0, 1.0]],
                &[[0.5, 0.0], [1.0, 0.0], [1.0, 0.5]],
                &[[0.5, 0.0], [0.75, 0.25], [0.5, 0.5], [0.25, 0.25]],
                &[[0.75, 0.25], [1.0, 0.5], [1.0, 1.0], [0.75, 0.75]],
                &[[0.5, 0.5], [0.75, 0.25], [0.75, 0.75]],
                &[[0.0, 0.0], [0.5, 0.0], [0.25, 0.25]],
            ]),
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        ),
    }
}
/// Umriss je Buchstabe: Kanten, die zwei Zellen desselben Teils gehören, fallen weg; gerade weitergehende Punkte auch
fn outlines(cells: Vec<(u8, Vec<[i32; 2]>)>) -> Vec<Vec<[i32; 2]>> {
    let mut names: Vec<u8> = cells.iter().map(|c| c.0).collect();
    names.sort_unstable();
    names.dedup();
    let mut out = vec![];
    for n in names {
        let all: Vec<([i32; 2], [i32; 2])> = cells.iter().filter(|c| c.0 == n).flat_map(|c| (0..c.1.len()).map(|i| (c.1[i], c.1[(i + 1) % c.1.len()])).collect::<Vec<_>>()).collect();
        let mut left: Vec<_> = all.iter().filter(|e| !all.contains(&(e.1, e.0))).copied().collect();
        let mut ring = vec![];
        let mut e = left.swap_remove(0);
        loop {
            ring.push(e.0);
            let Some(k) = left.iter().position(|q| q.0 == e.1) else { break };
            e = left.swap_remove(k);
        }
        let m = ring.len();
        let turn = |i: usize| {
            let (a, b, c) = (ring[(i + m - 1) % m], ring[i], ring[(i + 1) % m]);
            (b[0] - a[0]) * (c[1] - b[1]) != (b[1] - a[1]) * (c[0] - b[0])
        };
        out.push((0..m).filter(|i| turn(*i)).map(|i| ring[i]).collect());
    }
    out
}

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Rundung der Ecken: nach außen etwas mehr als der Fräser innen lässt
fn round(o: &Opts) -> XY {
    [(o.tool / 2.0 + 0.2).max(0.8), o.tool / 2.0]
}

pub fn game(o: &Opts) -> Result<Game, String> {
    if o.kind == "hanoi" { hanoi(o) } else { tiles(o) }
}
fn tiles(o: &Opts) -> Result<Game, String> {
    let [out, inner] = round(o);
    let (parts, field) = board(&o.kind);
    let big = |r: &[XY]| r.iter().map(|q| [q[0] * o.size, q[1] * o.size]).collect::<Vec<_>>();
    let (parts, field): (Vec<Vec<XY>>, Vec<XY>) = (parts.iter().map(|r| big(r)).collect(), big(&field));
    let mut pieces = vec![];
    // der Boden liegt auf dem Tisch, darauf Rahmen und Teile
    let z = if o.tray { o.t } else { 0.0 };
    for (i, r) in parts.iter().enumerate() {
        let shape = tidy(soften(r, o.play / 2.0 + out, inner));
        let shape = shrink(&shape, o.play / 2.0);
        // jedes Teil behält mindestens 6 mm an seiner breitesten Stelle
        if shape.len() < 3 || crate::motifs::widest(&shape).1 < 3.0f64.max(0.75 * o.tool) {
            return small();
        }
        let b = bounds(&shape);
        let at = Place::flat([b[0], b[1], z]);
        pieces.push(Piece { tint: Some(TINTS[i % 12]), ..Piece::new("brnPiece", area_of(shape.iter().map(|q| [q[0] - b[0], q[1] - b[1]]).collect()), vec![at]) });
    }
    let f = bounds(&field);
    if !o.tray {
        return Ok(Game { pieces, size: [f[2], f[3], o.t], ..Default::default() });
    }
    // unten breiter: Platz für den Text
    let foot = o.rim.max(16.0);
    let outer = [-o.rim, -foot, f[2] + o.rim, f[3] + o.rim];
    let plate = area_of(round_rect(outer[0], outer[1], outer[2], outer[3], (0.6 * o.rim).max(4.0)));
    let hole = tidy(soften(&field, inner.max(0.4), inner.max(0.4)));
    // Griffmulde am Rand: dort hebt der Finger das erste Teil heraus
    let r = (0.55 * o.rim).clamp(5.0, 9.0);
    let grip = match o.kind.as_str() {
        "tpuzzle" => [0.5 * f[2], f[3]],
        "hexiamond" => [f[2] * 2.0 / 3.0, f[3]],
        // oben auf dem rechten Bogen; am Dreieck mitten auf der rechten Seite
        "heart" => [f[2] * (0.5 + 1.0 / (2.0 + 2.0 * 2f64.sqrt())), f[3]],
        "triangle" => [0.75 * f[2], 0.5 * f[3]],
        _ => [0.5 * f[2], f[3]],
    };
    let opening = union(area_of(hole), &[area_of(circle(grip, r))])?;
    let frame = cut(plate.clone(), &[opening])?;
    if frame.len() != 1 || o.rim < r + 3.0 {
        return small();
    }
    let lines = if o.hint { inner_lines(&parts) } else { vec![] };
    let n = pieces.len();
    pieces.push(Piece::new("brnFrame", frame, vec![Place::flat([0.0, 0.0, o.t])]));
    pieces.push(Piece { lines, ..Piece::new("brnTray", plate, vec![Place::flat([0.0; 3])]) });
    Ok(Game { pieces, text: Some((n, [outer[0] + 6.0, outer[1] + 3.5, outer[2] - 6.0, -4.0])), size: [outer[2] - outer[0], outer[3] - outer[1], 2.0 * o.t], ..Default::default() })
}
fn shrink(r: &[XY], d: f64) -> Vec<XY> {
    if d <= 0.0 {
        return r.to_vec();
    }
    crate::polyoffset::offset_polygon(r, -d, 0.005).into_iter().max_by(|a, b| crate::polyoffset::polygon_area(a).total_cmp(&crate::polyoffset::polygon_area(b))).map(|r| crate::polyoffset::simplify_polygon(&r, 0.003)).unwrap_or_default()
}
/// jede Linie zwischen zwei Teilen genau einmal
fn inner_lines(parts: &[Vec<XY>]) -> Vec<ScoreLine> {
    let near = |a: XY, b: XY| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    let mut out: Vec<ScoreLine> = vec![];
    for (i, r) in parts.iter().enumerate() {
        for k in 0..r.len() {
            let (a, b) = (r[k], r[(k + 1) % r.len()]);
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            // was von dieser Kante gehört auch zu einem späteren Teil?
            for q in &parts[i + 1..] {
                for j in 0..q.len() {
                    let (c, d) = (q[j], q[(j + 1) % q.len()]);
                    let along = |p: XY| (p[0] - a[0]) * u[0] + (p[1] - a[1]) * u[1];
                    let off = |p: XY| ((p[0] - a[0]) * u[1] - (p[1] - a[1]) * u[0]).abs();
                    if off(c) > 1e-6 || off(d) > 1e-6 {
                        continue;
                    }
                    let (s, e) = (along(c).min(along(d)).max(0.0), along(c).max(along(d)).min(l));
                    if e - s > 1e-6 {
                        let p = |s: f64| [a[0] + u[0] * s, a[1] + u[1] * s];
                        out.push(ScoreLine { pts: vec![p(s), p(e)], closed: false });
                    }
                }
            }
        }
    }
    // gerade weitergehende Stücke zusammenhängen: weniger Ansetzen
    let mut i = 0;
    while i < out.len() {
        let mut j = i + 1;
        while j < out.len() {
            let (a, b) = (out[i].pts.clone(), out[j].pts.clone());
            let straight = |p: XY, q: XY, r: XY| ((q[0] - p[0]) * (r[1] - q[1]) - (q[1] - p[1]) * (r[0] - q[0])).abs() < 1e-6;
            let joined = [(a[0], a[1], b[0], b[1]), (a[0], a[1], b[1], b[0]), (a[1], a[0], b[0], b[1]), (a[1], a[0], b[1], b[0])].into_iter().find(|(p, q, r, s)| near(*q, *r) && straight(*p, *q, *s) && !near(*p, *s));
            if let Some((p, _, _, s)) = joined {
                out[i].pts = vec![p, s];
                out.remove(j);
                j = i + 1;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
    out
}

fn hanoi(o: &Opts) -> Result<Game, String> {
    let n = o.discs.clamp(3, 9);
    let hole = o.rod + 1.6;
    let least = hole + 14.0f64.max(3.0 * o.tool.min(6.0));
    let step = (o.size - least) / (n - 1) as f64;
    if step < 4.0 || o.rod < o.tool {
        return small();
    }
    // drei Stäbe, dazwischen passt die größte Scheibe zweimal mit Luft
    let pitch = o.size + 6.0;
    let (rim, foot) = (6.0, 18.0);
    let (w, d) = (3.0 * pitch + 2.0 * rim - 6.0, o.size + rim + foot);
    let mid = foot + o.size / 2.0;
    let rods: Vec<XY> = (0..3).map(|i| [rim + o.size / 2.0 + i as f64 * pitch, mid]).collect();
    let plate = area_of(round_rect(0.0, 0.0, w, d, 10.0));
    // die Löcher gehen nur durch die obere Platte, die Stäbe werden eingeleimt
    let top = cut(plate.clone(), &rods.iter().map(|q| area_of(circle(*q, (o.rod + o.play.min(0.3)) / 2.0))).collect::<Vec<Multi>>())?;
    let mut pieces = vec![Piece::new("brnTop", top, vec![Place::flat([0.0, 0.0, o.t])]), Piece::new("brnBase", plate, vec![Place::flat([0.0; 3])])];
    for i in 0..n {
        let r = (o.size - step * i as f64) / 2.0;
        let disc = cut(area_of(circle([r, r], r)), &[area_of(circle([r, r], hole / 2.0))])?;
        pieces.push(Piece { tint: Some(TINTS[i % 12]), ..Piece::new("brnDisc", disc, vec![Place::flat([rods[0][0] - r, mid - r, (2 + i) as f64 * o.t])]) });
    }
    let rod_len = ((n as f64 + 1.0) * o.t + (0.6 * o.t).max(6.0)).ceil();
    Ok(Game { pieces, text: Some((0, [12.0, 4.0, w - 12.0, foot - 3.0])), rods, rod_len, size: [w, d, o.t + rod_len] })
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    Opts { kind: kind.into(), size: if kind == "hanoi" { 80.0 } else { 150.0 }, rim: 13.0, tray: true, hint: true, discs: 6, rod: 8.0, t: 4.0, play: 0.4, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, thinnest};
    use crate::kit::{clash, inside};
    use crate::polyoffset::polygon_area;

    #[test]
    fn every_game_fits_its_tray() {
        for kind in KINDS {
            for (size, t, tool, play) in [(1.0, 4.0, 0.0, 0.4), (1.6, 6.0, 3.0, 0.5), (0.8, 3.0, 0.0, 0.0), (2.0, 9.0, 3.0, 0.8)] {
                let d = defaults(kind);
                let o = Opts { size: d.size * size, t, tool, play, rod: 8.0f64.max(tool), ..d };
                let name = format!("{kind} {} {t} {tool}", o.size);
                let g = game(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                if play > 0.0 {
                    assert_eq!(clash(&g.pieces, t, 0.02), None, "{name}");
                }
                for p in &g.pieces {
                    assert_eq!(p.area.len(), 1, "{name}");
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2])).0;
                    assert!(th > 2.4, "{name} {}: {th}", p.name);
                }
                let (i, q) = g.text.unwrap();
                assert!((0..=20).all(|k| (0..=4).all(|j| inside(&g.pieces[i].area, q[0] + (q[2] - q[0]) * k as f64 / 20.0, q[1] + (q[3] - q[1]) * j as f64 / 4.0))), "{name}");
                assert!(game(&Opts { tray: false, ..o.clone() }).unwrap().pieces.len() + 2 >= g.pieces.len() || kind == "hanoi");
            }
        }
        assert!(game(&Opts { size: 40.0, ..defaults("pentomino") }).is_err());
        assert!(game(&Opts { discs: 9, size: 50.0, ..defaults("hanoi") }).is_err());
    }

    /// von Hand: Zahl und Größe der Teile, zusammen genau das Spielfeld; jedes Teil passt in jede Ecke eines anderen
    #[test]
    fn pieces_by_hand() {
        for (kind, n, area) in [("tangram", 7, 1.0), ("tpuzzle", 4, 5.0 / 9.0), ("pentomino", 12, 0.6), ("hexiamond", 12, 36.0 * 0.75f64.sqrt() / 81.0), ("cross", 4, 5.0 / 9.0), ("triangle", 4, 0.75f64.sqrt() / 2.0)] {
            let (parts, field) = board(kind);
            assert_eq!(parts.len(), n);
            let a: Vec<f64> = parts.iter().map(|r| polygon_area(r)).collect();
            assert!(a.iter().all(|a| *a > 0.0) && (a.iter().sum::<f64>() - area).abs() < 1e-9 && (polygon_area(&field) - area).abs() < 1e-9, "{kind} {a:?}");
            if n == 12 {
                assert!(a.iter().all(|v| (v - area / 12.0).abs() < 1e-9), "{kind} {a:?}");
                // zwölf verschiedene Formen, auch gedreht und umgeklappt
                // rundherum Kantenlänge und Drehung, von jeder Ecke aus und auch gespiegelt: die kleinste Folge gehört zur Form
                let far = |r: &Vec<XY>| {
                    let m = r.len();
                    let walk = |r: &[XY]| -> Vec<i64> {
                        (0..m).flat_map(|i| {
                            let (a, b, c) = (r[i], r[(i + 1) % m], r[(i + 2) % m]);
                            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
                            [u[0].hypot(u[1]), (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1])].map(|v| (v * 1e6).round() as i64)
                        }).collect()
                    };
                    let flip: Vec<XY> = r.iter().rev().map(|q| [-q[0], q[1]]).collect();
                    [walk(r), walk(&flip)].into_iter().flat_map(|w| (0..m).map(move |i| [&w[2 * i..], &w[..2 * i]].concat())).min().unwrap()
                };
                let mut sums: Vec<Vec<i64>> = parts.iter().map(far).collect();
                sums.sort_unstable();
                sums.dedup();
                assert_eq!(sums.len(), 12, "{kind}");
            }
        }
        // Herz: Quadrat 4 und ein ganzer Kreis (48 Ecken je Viertel, daher etwas kleiner), auf die Breite 2 + 2 · √2 gebracht, gedreht um √2 größer
        let (parts, field) = board("heart");
        let a: f64 = parts.iter().map(|r| polygon_area(r)).sum();
        let wide = 2.0 + 2.0 * 2f64.sqrt();
        assert!(parts.len() == 9 && (a - polygon_area(&field)).abs() < 1e-9 && (a - 2.0 * (4.0 + std::f64::consts::PI) / (wide * wide)).abs() < 1e-3, "{a}");
        // Kreuz und Dreieck: die Seiten, die im Quadrat zusammenkommen, sind halb so lang wie seine Seite
        let len = |a: XY, b: XY| (a[0] - b[0]).hypot(a[1] - b[1]);
        let (cross, _) = board("cross");
        assert!(cross.iter().all(|r| (polygon_area(r) - 5.0 / 36.0).abs() < 1e-9 && (len(r[0], r[1]) - 5f64.sqrt() / 6.0).abs() < 1e-9 && (len(r[0], r[5]) - 5f64.sqrt() / 6.0).abs() < 1e-9));
        let (tri, _) = board("triangle");
        let side = (0.75f64.sqrt() / 2.0).sqrt();
        // der lange Schnitt ist genau die Seite des Quadrats; rechte Winkel an beiden Loten
        assert!((len(tri[0][1], tri[1][2]) - side).abs() < 1e-9 && (len(tri[0][1], tri[0][2]) + len(tri[2][2], tri[0][1]) - side).abs() < 1e-9);
        assert!((len(tri[1][0], tri[1][1]) - side / 2.0).abs() < 1e-9 && (len(tri[2][1], tri[2][2]) - side / 2.0).abs() < 1e-9);
        // größtes Dreieck des Tangrams 150: ein Viertel des Quadrats, rundum 0,2 mm kleiner
        let g = game(&defaults("tangram")).unwrap();
        let a = material(&g.pieces[0].area);
        assert!((a - (5625.0 - 0.2 * (150.0 + 2.0 * 106.066))).abs() < 3.0, "{a}");
        // die Lösung im Boden: jede Linie nur einmal, zusammen so lang wie die Schnitte im Quadrat
        let l: f64 = g.pieces.last().unwrap().lines.iter().map(|l| (l.pts[0][0] - l.pts[1][0]).hypot(l.pts[0][1] - l.pts[1][1])).sum();
        // ganze Diagonale, die andere von (0, 1) bis (0,75, 0,25), dazu (0,5, 0)–(1, 0,5), (0,5, 0)–(0,25, 0,25) und (0,75, 0,25)–(0,75, 0,75)
        let want = 150.0 * (2f64.sqrt() + 0.75 * 2f64.sqrt() + 0.5f64.sqrt() + 0.125f64.sqrt() + 0.5);
        assert!((l - want).abs() < 1e-6, "{l} {want}");
        let h = game(&defaults("hanoi")).unwrap();
        assert_eq!((h.pieces.len(), h.rods.len(), h.rod_len), (8, 3, 34.0));
    }
}
