//! ADVENTSKALENDER: ein Baum aus Leisten an zwei Schnüren, ein Baum aus einem Stück auf zwei Füßen oder nur die Nummernschilder.
//! An jedem Loch hängt ein Säckchen, darüber steht die Nummer.
use crate::flatkit::{area_of, circle, cut, rect, slot, soften, tidy, XY};
use crate::kit::{plate, Piece, Place};
use crate::motifs::{bounds, gap};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["slats", "tree", "tags"];
/// Schilder: rund, Anhänger mit schrägen Ecken, Haus, Stern, Tanne
pub const TAGS: [&str; 5] = ["round", "label", "house", "star", "tree"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// so viele Türchen
    pub days: usize,
    /// Nummern durcheinander
    pub mixed: bool,
    /// Breite unten, beim Baum aus einem Stück auch die Höhe
    pub w: f64,
    pub h: f64,
    /// Leisten: Zahl, Höhe, Abstand dazwischen
    pub rows: usize,
    pub bar: f64,
    pub apart: f64,
    pub hole: f64,
    /// Stern auf der Spitze
    pub star: bool,
    /// Schilder: Form (Ø 1, Mitte 0; leer = rund) und Größe
    pub tag: Vec<XY>,
    pub size: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
/// Feld für eine Nummer auf einem Teil
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub piece: usize,
    pub at: [f64; 4],
    pub day: usize,
}
#[derive(Clone, Debug, Default)]
pub struct Calendar {
    pub pieces: Vec<Piece>,
    pub spots: Vec<Spot>,
    pub size: [f64; 3],
    /// Verlauf der Schnüre, nur zum Zeigen
    pub cords: Vec<[[f64; 3]; 2]>,
    /// so lang ist eine der beiden Schnüre ungefähr
    pub cord: f64,
}

pub fn calendar(o: &Opts) -> Result<Calendar, String> {
    match o.kind.as_str() {
        "slats" => slats(o),
        "tree" => tree(o),
        _ => tags(o),
    }
}

/// Reihenfolge der Nummern; durcheinander heißt immer gleich gemischt, damit Vorschau und Schnitt dasselbe zeigen
pub fn order(days: usize, mixed: bool) -> Vec<usize> {
    let mut v: Vec<usize> = (1..=days).collect();
    if mixed {
        let mut s = 20_241u64;
        for i in (1..days).rev() {
            s = (s * 1_103_515_245 + 12_345) % 2_147_483_648;
            v.swap(i, (s >> 8) as usize % (i + 1));
        }
    }
    v
}
/// `days` auf Reihen verteilen, je nach Platz (`room`), höchstens `cap` je Reihe und mindestens eins
pub fn share(days: usize, room: &[f64], cap: &[usize]) -> Option<Vec<usize>> {
    let n = room.len();
    if n == 0 || cap.iter().any(|c| *c == 0) || days < n || cap.iter().sum::<usize>() < days {
        return None;
    }
    let mut v = vec![1usize; n];
    for _ in n..days {
        // die Reihe bekommt eins mehr, in der danach am meisten Platz je Stück bleibt
        let i = (0..n).filter(|i| v[*i] < cap[*i]).max_by(|a, b| (room[*a] / (v[*a] + 1) as f64).total_cmp(&(room[*b] / (v[*b] + 1) as f64)).then(a.cmp(b)))?;
        v[i] += 1;
    }
    Some(v)
}
/// so viel Platz braucht eine Nummer mindestens in der Breite
const CELL: f64 = 22.0;

fn hole_r(o: &Opts) -> f64 {
    (o.hole / 2.0).max(if o.tool > 0.0 { o.tool / 2.0 + 0.05 } else { 0.0 })
}
fn star(d: f64) -> Vec<XY> {
    tidy(soften(&crate::seasonshapes::star_points(0.0, 0.0, 5, d / 2.0, 0.24 * d), 1.0, 1.0))
}

fn slats(o: &Opts) -> Result<Calendar, String> {
    let (n, b, r) = (o.rows, o.bar, hole_r(o));
    let w0 = (0.26 * o.w).max(CELL + 40.0).min(o.w);
    let len = |i: usize| if n > 1 { w0 + (o.w - w0) * i as f64 / (n - 1) as f64 } else { o.w };
    let edge = r + 5.0;
    // am Rand sitzt das Loch für die Schnur, dazwischen die Nummern
    let room: Vec<f64> = (0..n).map(|i| len(i) - 2.0 * (2.0 * edge + 1.0)).collect();
    let cap: Vec<usize> = room.iter().map(|q| (q / CELL).floor().max(0.0) as usize).collect();
    let share = share(o.days, &room, &cap).ok_or("small")?;
    if b < 2.0 * r + 18.0 {
        return Err("small".into());
    }
    let day = order(o.days, o.mixed);
    let step = b + o.apart;
    // die Enden sind so schräg wie der ganze Baum
    let lean = if n > 1 { (o.w - w0) / 2.0 / (n - 1) as f64 / step * b } else { 0.0 };
    let mut out = Calendar::default();
    let (mut k, mut ends) = (0, vec![]);
    for i in 0..n {
        let (l, z) = (len(i), (n - 1 - i) as f64 * step);
        let ring = soften(&[[-l / 2.0, 0.0], [l / 2.0, 0.0], [l / 2.0 - lean, b], [-l / 2.0 + lean, b]], 3.0, 0.0);
        let x = l / 2.0 - lean / 2.0 - edge;
        ends.push([x, z + b / 2.0]);
        let mut holes: Vec<Multi> = [-x, x].map(|x| area_of(circle([x, b / 2.0], r))).to_vec();
        let c = room[i] / share[i] as f64;
        for j in 0..share[i] {
            let x = -room[i] / 2.0 + (j as f64 + 0.5) * c;
            holes.push(area_of(circle([x, r + 3.5], r)));
            let y = 2.0 * r + 6.5;
            let half = (0.5 * c - 2.0).min(0.9 * (b - 3.5 - y));
            out.spots.push(Spot { piece: i, at: [x - half, y, x + half, b - 3.5], day: day[k] });
            k += 1;
        }
        out.pieces.push(Piece::new("advBar", plate(area_of(tidy(ring)), &holes)?, vec![Place::front([0.0, o.t, z])]));
    }
    let top = (n - 1) as f64 * step + b;
    // beide Schnüre laufen oben zusammen
    let d = (1.5 * b).max(50.0);
    let peak = top + 0.5 * o.apart + if o.star { d } else { 20.0 };
    if o.star {
        let hole = star_hole(d, r);
        let area = plate(area_of(star(d)), &[area_of(circle([0.0, hole], r)), area_of(circle([0.0, -0.1 * d], r))])?;
        out.pieces.push(Piece::new("advStar", area, vec![Place::front([0.0, o.t, peak - hole])]));
    }
    let knot = if o.star { peak - 0.1 * d - star_hole(d, r) } else { peak };
    for s in [-1.0, 1.0] {
        let mut a = [0.0, 0.5 * o.t, knot];
        for e in &ends {
            let q = [s * e[0], 0.5 * o.t, e[1]];
            out.cords.push([a, q]);
            a = q;
        }
    }
    out.cord = (0..n).map(|i| { let c = &out.cords[i]; (c[1][0] - c[0][0]).hypot(c[1][2] - c[0][2]) }).sum::<f64>() + 12.0 * n as f64 + 60.0;
    out.size = [o.w, o.t, peak + 8.0];
    Ok(out)
}
/// Höhe des oberen Lochs im Stern über seiner Mitte
fn star_hole(d: f64, r: f64) -> f64 {
    let s = star(d);
    let up = bounds(&s)[3];
    (0..200).map(|i| up - i as f64 * 0.1).find(|y| gap(&s, [0.0, *y]) >= r + 3.0).unwrap_or(0.0)
}

/// Tanne aus einem Stück: drei Stufen mit weichen Ästen, unten ein Stamm; Unterkante y = 0
pub fn fir(w: f64, h: f64) -> Vec<XY> {
    let trunk = 0.07 * h;
    let y = |q: f64| trunk + (h - trunk) * q;
    // je Stufe: äußere Spitze, dann ein Stück nach innen
    let right = [[0.16 * w, 0.0], [0.16 * w, trunk], [0.5 * w, y(0.0)], [0.31 * w, y(0.36)], [0.4 * w, y(0.335)], [0.21 * w, y(0.67)], [0.285 * w, y(0.65)], [0.0, h]];
    let mut p = right.to_vec();
    p.extend(right[..7].iter().rev().map(|q| [-q[0], q[1]]));
    tidy(soften(&p, 0.012 * w, 0.02 * w))
}

fn tree(o: &Opts) -> Result<Calendar, String> {
    let (w, h, t, r) = (o.w, o.h, o.t, hole_r(o));
    let ring = fir(w, h);
    let foot = (0.14 * h).clamp(30.0, 60.0);
    // Reihen: jede Zelle hat unten das Loch, darüber die Nummer
    let tall = 2.0 * r + 5.0 + 13.0;
    let (low, high) = (0.07 * h + 4.0, 0.93 * h);
    let chord = |y: f64| { let mut x = 0.0; while gap(&ring, [x, y]) > 5.0 { x += 0.5; } x };
    // so viele Reihen, wie es braucht: wenige große Zellen sehen besser aus als viele kleine
    let mut found = None;
    for n in 2..=((high - low) / tall).floor().max(0.0) as usize {
        let step = (high - low) / n as f64;
        let rooms: Vec<f64> = (0..n).map(|i| low + (i as f64 + 0.5) * step).map(|y| 2.0 * chord(y - tall / 2.0).min(chord(y + tall / 2.0)).min(chord(y))).collect();
        let rows: Vec<usize> = (0..n).filter(|i| rooms[*i] >= CELL).collect();
        let room: Vec<f64> = rows.iter().map(|i| rooms[*i]).collect();
        let cap: Vec<usize> = room.iter().map(|q| (q / CELL).floor() as usize).collect();
        let Some(v) = share(o.days, &room, &cap) else { continue };
        let cell = (0..room.len()).map(|i| room[i] / v[i] as f64).fold(step * 1.15, f64::min);
        if found.as_ref().is_none_or(|f: &(f64, f64, Vec<(f64, f64, usize)>)| cell > f.0) {
            found = Some((cell, step, (0..room.len()).map(|i| (low + (rows[i] as f64 + 0.5) * step, room[i], v[i])).collect()));
        }
    }
    let (_, step, mut rows) = found.ok_or("small")?;
    rows.reverse();
    let day = order(o.days, o.mixed);
    // zwei Füße quer dazu, verblattet: Baum von unten, Fuß von oben geschlitzt
    let (xs, g, half) = (0.16 * w - (2.0 * t).max(8.0), (t + o.play) / 2.0, 0.45 * foot);
    if xs < 1.5 * t + 3.0 || half > 0.07 * h + 0.5 * foot {
        return Err("small".into());
    }
    let mut holes: Vec<Multi> = [-xs, xs].map(|x| area_of(slot(x - g, -5.0, x + g, half + o.play / 2.0, o.tool, [false, false, true, true]))).to_vec();
    let mut cells = vec![];
    for (y, room, n) in rows {
        let c = room / n as f64;
        cells.extend((0..n).map(|j| (-room / 2.0 + (j as f64 + 0.5) * c, y - tall / 2.0, c)));
    }
    holes.extend(cells.iter().map(|(x, y, _)| area_of(circle([*x, y + r], r))));
    let spots = |big: f64| -> Vec<Spot> {
        let half = |c: f64| (0.5 * c - 2.0).min(11.0 / 13.0 * big);
        cells.iter().zip(&day).map(|((x, y, c), d)| Spot { piece: 0, at: [x - half(*c), y + tall - 13.0, x + half(*c), y + tall - 13.0 + big], day: *d }).collect()
    };
    // die unterste Reihe weicht den Schlitzen aus: beide liegen übereinander, wenn der Baum klein ist
    let hit = |s: &Spot| xs - g - 3.0 < s.at[0].abs().max(s.at[2].abs()) && xs + g + 3.0 > s.at[0].abs().min(s.at[2].abs()) && s.at[1] - tall + 11.0 < half + 3.0;
    // in einem großen Baum wachsen die Nummern mit, solange sie weder den Rand noch das Loch darüber berühren
    let fits = |big: f64| spots(big).iter().all(|s| !hit(s) && [s.at[0], s.at[2]].iter().all(|x| [s.at[1], s.at[3]].iter().all(|y| gap(&ring, [*x, *y]) > 4.0)));
    let mut big = 13.0;
    while big + 0.5 <= (step - tall + 9.0).min(0.42 * step).min(40.0) && fits(big + 0.5) {
        big += 0.5;
    }
    let mut out = Calendar { spots: spots(big), ..Default::default() };
    if out.spots.iter().any(hit) {
        return Err("small".into());
    }
    let body = plate(area_of(ring), &holes)?;
    let l = (0.42 * h).max(90.0);
    let leg = tidy(soften(&[[-l / 2.0, 0.0], [l / 2.0, 0.0], [l / 2.0, 0.3 * foot], [0.12 * l, foot], [-0.12 * l, foot], [-l / 2.0, 0.3 * foot]], 4.0, 4.0));
    let leg = cut(area_of(leg), &[area_of(slot(-g, half - o.play / 2.0, g, foot + 5.0, o.tool, [true, true, false, false])), rect(-0.2 * l, -5.0, 0.2 * l, 3.0f64.min(0.2 * half))])?;
    out.pieces = vec![Piece::new("advTree", body, vec![Place::front([0.0, t / 2.0, 0.0])]), Piece::new("advFoot", leg, [-xs, xs].map(|x| Place::side([x - t / 2.0, 0.0, 0.0])).to_vec())];
    out.size = [w, l, h];
    Ok(out)
}

fn tags(o: &Opts) -> Result<Calendar, String> {
    let (s, r) = (o.size, hole_r(o));
    // Umriss mit Ø `size`; ein rundes Schild ist der Normalfall
    let ring = if o.tag.is_empty() { circle([0.0, 0.0], s / 2.0) } else { tidy(soften(&o.tag.iter().map(|q| [q[0] * s, q[1] * s]).collect::<Vec<_>>(), 0.6, 0.4f64.max(o.tool / 2.0))) };
    let b = bounds(&ring);
    let hole = (0..400).map(|i| b[3] - i as f64 * 0.1).find(|y| gap(&ring, [0.0, *y]) >= r + 2.4).filter(|y| *y > 0.0).ok_or("small")?;
    // Feld für die Nummer: so groß wie möglich unter dem Loch, doppelt so breit wie hoch gedacht
    let fits = |c: f64, q: f64| [[-q, -0.62 * q], [q, -0.62 * q], [q, 0.62 * q], [-q, 0.62 * q], [0.0, -0.62 * q]].iter().all(|k| gap(&ring, [k[0], c + k[1]]) > 1.8) && c + 0.62 * q < hole - r - 1.2;
    let (mut c, mut q) = (0.0, 0.0);
    for i in 0..=60 {
        let y = b[1] + (b[3] - b[1]) * i as f64 / 60.0;
        while fits(y, q + 0.1) {
            (c, q) = (y, q + 0.1);
        }
    }
    if q < 4.0 {
        return Err("small".into());
    }
    let area = plate(area_of(ring), &[area_of(circle([0.0, hole], r))])?;
    let day = order(o.days, false);
    let across = (o.days as f64).sqrt().ceil() as usize;
    let mut out = Calendar { size: [b[2] - b[0], b[3] - b[1], o.t], ..Default::default() };
    for (i, d) in day.into_iter().enumerate() {
        // aufrecht in Reihen wie an einer Wand, die Eins oben links
        let at = [(i % across) as f64 * (b[2] - b[0] + 8.0), ((o.days - 1) / across - i / across) as f64 * (b[3] - b[1] + 8.0)];
        out.pieces.push(Piece::new("advTag", area.clone(), vec![Place::front([at[0], o.t, at[1] - b[1]])]));
        out.spots.push(Spot { piece: i, at: [-q, c - 0.62 * q, q, c + 0.62 * q], day: d });
    }
    Ok(out)
}

/// Vorlage für das Schild (Ø 1); leer = rund
pub fn tag_shape(id: &str) -> Vec<XY> {
    match id {
        "round" => vec![],
        "label" => vec![[-0.36, -0.5], [0.36, -0.5], [0.36, 0.28], [0.16, 0.5], [-0.16, 0.5], [-0.36, 0.28]],
        "house" => vec![[-0.35, -0.5], [0.35, -0.5], [0.35, 0.02], [0.46, 0.02], [0.0, 0.5], [-0.46, 0.02], [-0.35, 0.02]],
        // dicker als ein gewöhnlicher Stern, damit die Nummer Platz hat
        "star" => crate::seasonshapes::star_points(0.0, 0.0, 5, 0.5, 0.3),
        _ => fir(92.0, 100.0).iter().map(|q| [q[0] / 100.0, q[1] / 100.0 - 0.5]).collect(),
    }
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    Opts { kind: kind.into(), days: 24, mixed: false, w: 285.0, h: 290.0, rows: 7, bar: 32.0, apart: 50.0, hole: 4.0, star: true, tag: vec![], size: 36.0, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn check(o: &Opts, name: &str) -> Calendar {
        let c = calendar(o).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(clash(&c.pieces, o.t, 0.03), None, "{name}");
        for p in &c.pieces {
            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
            let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
            assert!(th.0 > 2.2, "{name} {}: {th:?}", p.name);
        }
        // jede Nummer genau einmal, ihr Feld liegt ganz im Holz und neben keinem Loch
        let mut d: Vec<usize> = c.spots.iter().map(|s| s.day).collect();
        d.sort();
        assert_eq!(d, (1..=o.days).collect::<Vec<_>>(), "{name}");
        for s in &c.spots {
            let q = s.at;
            assert!(q[2] - q[0] > 8.0 && q[3] - q[1] > 4.9, "{name}: {q:?}");
            for i in 0..=8 {
                for j in 0..=8 {
                    let p = [q[0] + (q[2] - q[0]) * i as f64 / 8.0, q[1] + (q[3] - q[1]) * j as f64 / 8.0];
                    assert!(inside(&c.pieces[s.piece].area, p[0], p[1]), "{name} {}: {p:?}", s.day);
                }
            }
        }
        c
    }
    #[test]
    fn every_calendar_has_all_numbers() {
        for kind in ["slats", "tree"] {
            for (days, w, h, rows, bar, t, tool, mixed) in [(24, 285.0, 290.0, 7, 32.0, 4.0, 0.0, false), (24, 600.0, 700.0, 6, 45.0, 6.0, 3.0, true), (4, 200.0, 240.0, 4, 30.0, 3.0, 0.0, false), (31, 420.0, 480.0, 8, 36.0, 9.0, 4.0, true)] {
                let o = Opts { days, w, h, rows, bar, t, tool, mixed, ..defaults(kind) };
                let c = check(&o, &format!("{kind} {days} {w}"));
                assert_eq!(c.pieces.iter().filter(|p| p.name != "advStar").map(|p| p.at.len()).sum::<usize>(), if kind == "tree" { 3 } else { rows });
            }
        }
        for tag in TAGS {
            for (size, tool) in [(36.0, 0.0), (60.0, 3.0)] {
                check(&Opts { tag: tag_shape(tag), size, tool, ..defaults("tags") }, tag);
            }
        }
        assert!(calendar(&Opts { w: 120.0, ..defaults("slats") }).is_err());
        assert!(calendar(&Opts { w: 120.0, h: 120.0, ..defaults("tree") }).is_err());
    }
    /// von Hand: Platz 1, 2, 3 für 6 Stück gibt 1, 2, 3; gemischt ist keine Nummer doppelt und nicht alles auf seinem Platz
    #[test]
    fn numbers_are_shared_out() {
        assert_eq!(share(6, &[1.0, 2.0, 3.0], &[9, 9, 9]).unwrap(), vec![1, 2, 3]);
        assert_eq!(share(6, &[1.0, 2.0, 3.0], &[9, 9, 2]).unwrap(), vec![1, 3, 2]);
        assert!(share(6, &[1.0, 2.0, 3.0], &[1, 1, 1]).is_none());
        let m = order(24, true);
        assert_eq!(m.iter().sum::<usize>(), 300);
        assert!((0..24).filter(|i| m[*i] == i + 1).count() < 4 && m == order(24, true));
    }
}
