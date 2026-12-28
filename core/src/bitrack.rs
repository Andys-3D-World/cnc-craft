//! HALTER FÜR FRÄSER, BOHRER UND SPANNZANGEN in drei Arten: `desk` = schräge Platte mit Löchern, `stairs` = jede Reihe eine Stufe höher,
//! `block` = aufeinander geleimte Lagen für die Schublade, `wall` = die Reihen übereinander vor einer Rückwand zum Anschrauben. Jede Reihe hat ihr eigenes Maß, auf Wunsch wächst es von Loch zu Loch.
//! Unter den Löchern liegt eine Platte ohne Löcher: So steckt alles gleich tief. Vorn ist y = 0, unten z = 0, links x = 0.
use crate::flatkit::{area_of, circle, rect, round_rect, slot, soften, turned, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 4] = ["desk", "stairs", "block", "wall"];
/// größter Durchmesser der Spannzangen nach DIN 6499 / ISO 15488 in mm
pub const COLLETS: [(&str, f64); 6] = [("ER11", 11.5), ("ER16", 17.0), ("ER20", 21.0), ("ER25", 26.0), ("ER32", 33.0), ("ER40", 41.0)];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// Maß des ersten Schafts, Zahl der Löcher, so viel dicker ist jeder weitere
    pub d: f64,
    pub n: usize,
    pub step: f64,
}
impl Row {
    pub fn sizes(&self) -> Vec<f64> {
        (0..self.n.max(1)).map(|i| (self.d + i as f64 * self.step).max(0.5)).collect()
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// vorderste Reihe zuerst
    pub rows: Vec<Row>,
    /// so viel weiter als der Schaft ist das Loch
    pub fit: f64,
    /// frei zwischen zwei Löchern (die Köpfe sind oft dicker als der Schaft)
    pub web: f64,
    /// Höhe der Schrift vor den Löchern, 0 = keine
    pub lab: f64,
    /// so tief stecken die Schäfte
    pub sink: f64,
    /// desk: Neigung in Grad; stairs: Höhe je Stufe
    pub tilt: f64,
    pub rise: f64,
    pub t: f64,
    /// Platz für einen Namen: Brett vorn, bei `block` ein Streifen
    pub front: bool,
    pub play: f64,
    pub tool: f64,
}
/// so viele Reihen und Löcher je Reihe nimmt die Liste an
pub const MOST: [usize; 2] = [12, 30];
/// Reihen aus Text, eine je Zeile (oder mit Semikolon): `Anzahl x Maß`, dahinter `+ Schritt` und eine eigene Beschriftung.
/// Zurück: Reihen mit Beschriftung und die Zeilen, die nicht zu lesen waren
pub fn rows(text: &str) -> (Vec<(Row, String)>, Vec<String>) {
    let (mut out, mut bad) = (vec![], vec![]);
    for line in text.split(['\n', ';']).map(str::trim).filter(|l| !l.is_empty()) {
        match one_row(line).filter(|_| out.len() < MOST[0]) {
            Some(r) => out.push(r),
            None => bad.push(line.to_string()),
        }
    }
    (out, bad)
}
/// Zahl am Anfang, auch mit Komma; der Rest dahinter
fn number(s: &str) -> Option<(f64, &str)> {
    let s = s.trim_start();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(s.len());
    let v = s[..end].trim_end_matches([',', '.']).replace(',', ".").parse::<f64>().ok()?;
    Some((v, s[end..].trim_start()))
}
fn one_row(line: &str) -> Option<(Row, String)> {
    let (n, rest) = number(line)?;
    let (d, rest) = number(rest.strip_prefix(['x', 'X', '×', '*'])?)?;
    let (step, rest) = match rest.strip_prefix('+') {
        Some(r) => number(r)?,
        None => (0.0, rest),
    };
    let ok = n.fract() == 0.0 && (1.0..=MOST[1] as f64).contains(&n) && (0.5..=80.0).contains(&d) && (d + (n - 1.0) * step) <= 80.0;
    ok.then(|| (Row { d, n: n as usize, step }, rest.chars().take(12).collect::<String>().trim().to_string()))
}
/// Feld für das Maß: vor einem Loch, oder (gleiche Löcher) eins für die ganze Reihe
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub piece: usize,
    pub row: usize,
    pub hole: Option<usize>,
    pub field: [f64; 4],
}
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub pieces: Vec<Piece>,
    pub holes: usize,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    pub text: Option<(usize, [f64; 4])>,
    pub labels: Vec<Label>,
}

/// Reihen in der Ebene der Platte: Anfang, Ende, Löcher (Mitte, Durchmesser), Felder
struct Line {
    y0: f64,
    y1: f64,
    holes: Vec<(XY, f64)>,
    fields: Vec<(Option<usize>, [f64; 4])>,
}
/// `pad` = Rand vor der ersten und hinter der letzten Reihe zusätzlich zum halben Steg
fn lines(o: &Opts, pad: f64) -> (f64, Vec<Line>) {
    let all: Vec<Vec<f64>> = o.rows.iter().map(|r| r.sizes().iter().map(|d| d + o.fit).collect()).collect();
    let wide = all.iter().map(|r| r.iter().sum::<f64>() + (r.len() + 1) as f64 * o.web).fold(0.0, f64::max);
    let mut y = 0.0;
    let last = all.len().saturating_sub(1);
    let out = all
        .iter()
        .enumerate()
        .map(|(j, r)| {
            let big = r.iter().fold(0.0_f64, |m, d| m.max(*d));
            let free = (wide - r.iter().sum::<f64>()) / (r.len() + 1) as f64;
            let y0 = y;
            let base = y0 + if j == 0 { pad } else { 0.0 };
            let c = base + o.web / 2.0 + o.lab + big / 2.0;
            let mut x = 0.0;
            let mut holes: Vec<(XY, f64)> = vec![];
            for d in r {
                x += free + d / 2.0;
                holes.push(([x, c], *d));
                x += d / 2.0;
            }
            // die Schrift steht näher am eigenen Loch als an der Reihe davor
            let (l0, l1) = (base + o.web / 4.0, base + o.web / 4.0 + o.lab);
            let fields = if o.lab <= 0.0 {
                vec![]
            } else if o.rows[j].step != 0.0 && r.len() > 1 {
                holes.iter().enumerate().map(|(i, h)| (Some(i), [h.0[0] - (h.1 + free) / 2.0 + 0.6, l0, h.0[0] + (h.1 + free) / 2.0 - 0.6, l1])).collect()
            } else {
                vec![(None, [o.web / 2.0, l0, wide - o.web / 2.0, l1])]
            };
            y = c + big / 2.0 + o.web / 2.0 + if j == last { pad } else { 0.0 };
            Line { y0, y1: y, holes, fields }
        })
        .collect();
    (wide, out)
}
fn drilled(list: &[(XY, f64)], up: f64) -> Vec<Multi> {
    list.iter().map(|h| area_of(circle([h.0[0], h.0[1] - up], h.1 / 2.0))).collect()
}

pub fn rack(o: &Opts) -> Result<Rack, String> {
    if o.rows.is_empty() {
        return Err("empty".into());
    }
    match o.kind.as_str() {
        "block" => block(o),
        "stairs" => stairs(o),
        "wall" => wall(o),
        _ => desk(o),
    }
}
fn block(o: &Opts) -> Result<Rack, String> {
    let (w, rows) = lines(o, o.web / 2.0);
    // Streifen für den Namen vor der ersten Reihe
    let strip = if o.front { 14.0 } else { 0.0 };
    let deep = rows[rows.len() - 1].y1 + strip;
    let form = round_rect(0.0, 0.0, w, deep, (o.web * 0.8).min(8.0));
    let holes: Vec<Multi> = rows.iter().flat_map(|r| drilled(&r.holes, -strip)).collect();
    let open = plate(area_of(form.clone()), &holes)?;
    let n = ((o.sink / o.t - 0.05).ceil() as usize).max(1);
    let at = |i: usize| Place::flat([0.0, 0.0, i as f64 * o.t]);
    let mut pieces = vec![Piece::new("bitTop", open.clone(), vec![at(n)])];
    if n > 1 {
        pieces.push(Piece::new("bitLayer", open, (1..n).map(at).collect()));
    }
    pieces.push(Piece::new("bitBottom", area_of(form), vec![at(0)]));
    let labels = rows.iter().enumerate().flat_map(|(j, r)| r.fields.iter().map(move |f| Label { piece: 0, row: j, hole: f.0, field: [f.1[0], f.1[1] + strip, f.1[2], f.1[3] + strip] })).collect();
    let m = (o.web / 2.0).max(3.0);
    Ok(Rack { pieces, holes: holes.len(), size: [w, deep, (n + 1) as f64 * o.t], text: o.front.then_some((0, [m, 3.5, w - m, strip - 1.5])), labels })
}
/// Platte zwischen den Seiten: Zapfen links und rechts, dazu ihre Schlitze in der Seite. `at` = vordere Unterkante dort (y, z),
/// `a` = Neigung nach hinten oben
fn between(o: &Opts, wide: f64, len: f64, at: XY, a: f64, holes: &[Multi], name: &'static str, cuts: &mut Vec<Multi>) -> Result<Piece, String> {
    let (t, p) = (o.t, o.play / 2.0);
    let k = tabs(len, 70.0, t);
    let mut tn = tenons([wide, 0.0], [wide, len], &k, t);
    tn.extend(tenons([0.0, len], [0.0, 0.0], &k.iter().map(|q| [len - q[1], len - q[0]]).collect::<Vec<_>>(), t));
    cuts.extend(k.iter().map(|q| area_of(turned(slot(q[0] - p, -p, q[1] + p, t + p, o.tool, [true; 4]), a, at))));
    let (s, c) = a.sin_cos();
    Ok(Piece::new(name, plate(with_tenons(rect(0.0, 0.0, wide, len), &tn, o.tool)?, holes)?, vec![Place { o: [t, at[0], at[1]], u: [1.0, 0.0, 0.0], v: [0.0, c, s] }]))
}
/// Rand der Seiten neben den Schlitzen, Füße, Rand vor und hinter den Reihen
fn frame(o: &Opts) -> (f64, f64, f64) {
    ((1.2 * o.t).max(5.0), (2.0 * o.t).max(8.0), if o.front { (o.web / 2.0).max(o.t + 1.5) } else { (o.web / 2.0).max(1.5) })
}
/// Brett vorn zwischen den Seiten, `h` hoch
fn board(o: &Opts, wide: f64, m: f64, foot: f64, h: f64, cuts: &mut Vec<Multi>) -> Result<(Piece, [f64; 4]), String> {
    let t = o.t;
    let k = tabs(h, 60.0, t);
    let mut tn = tenons([wide, 0.0], [wide, h], &k, t);
    tn.extend(tenons([0.0, h], [0.0, 0.0], &k.iter().map(|q| [h - q[1], h - q[0]]).collect::<Vec<_>>(), t));
    cuts.extend(mortises([m + t / 2.0, foot], true, &k, t, o.play, o.tool));
    let e = (0.14 * h).max(2.0);
    Ok((Piece::new("bitFront", with_tenons(rect(0.0, 0.0, wide, h), &tn, o.tool)?, vec![Place::front([t, m + t, foot])]), [e, e, wide - e, h - e]))
}
/// Seite: Umriss, unten ein Bogen zwischen zwei Füßen, die Schlitze; links und rechts gleich
fn sides(o: &Opts, e: &[XY], r: f64, w: f64, depth: f64, foot: f64, mut cuts: Vec<Multi>) -> Result<Piece, String> {
    let leg = (0.18 * depth).max(2.0 * o.t);
    if depth - 2.0 * leg > 10.0 {
        cuts.push(area_of(round_rect(leg, -foot, depth - leg, foot * 0.5, foot * 0.5)));
    }
    Ok(Piece::new("bitSide", plate(area_of(soften(e, r, o.tool / 2.0)), &cuts)?, vec![Place::side([0.0; 3]), Place::side([w - o.t, 0.0, 0.0])]))
}
fn desk(o: &Opts) -> Result<Rack, String> {
    let t = o.t;
    let a = o.tilt.clamp(0.0, 60.0).to_radians();
    let (s, c) = a.sin_cos();
    let (m, foot, pad) = frame(o);
    let (wide, rows) = lines(o, pad);
    let long = rows[rows.len() - 1].y1;
    // vordere Oberkante der Lochplatte
    let z = foot + (o.sink + t) * c;
    let edge = m;
    let mut cuts: Vec<Multi> = vec![];
    let holes: Vec<Multi> = rows.iter().flat_map(|r| drilled(&r.holes, 0.0)).collect();
    let mut pieces = vec![between(o, wide, long, [m + t * s, z - t * c], a, &holes, "bitTop", &mut cuts)?];
    // die Platte darunter beginnt hinter dem Brett vorn
    let start = if o.front { ((t + 0.3 - o.sink * s) / c).max(0.0) } else { 0.0 };
    let low = o.sink + t;
    pieces.push(between(o, wide, long - start, [m + low * s + start * c, z - low * c + start * s], a, &[], "bitStop", &mut cuts)?);
    let mut text = None;
    if o.front {
        let (p, b) = board(o, wide, m, foot, o.sink * c - 0.2, &mut cuts)?;
        text = Some((pieces.len(), b));
        pieces.push(p);
    }
    let depth = m + long * c + low * s + m;
    // Oberkante der Seite: gleichlaufend mit der Platte, `edge` darüber, hinten waagerecht
    let top = |y: f64| z + edge * c + (y - m + edge * s) * s / c;
    let y1 = (m + long * c + 0.5 * m).min(depth);
    let mut e: Vec<XY> = vec![[0.0, 0.0], [depth, 0.0], [depth, top(y1)]];
    if depth - y1 > 0.1 && s > 1e-6 {
        e.push([y1, top(y1)]);
    }
    e.push([0.0, top(0.0)]);
    let w = wide + 2.0 * t;
    let size = [w, depth, top(y1)];
    let labels = rows.iter().enumerate().flat_map(|(j, r)| r.fields.iter().map(move |f| Label { piece: 0, row: j, hole: f.0, field: f.1 })).collect();
    pieces.push(sides(o, &e, 0.6 * m, w, depth, foot, cuts)?);
    Ok(Rack { pieces, holes: holes.len(), size, text, labels })
}
fn stairs(o: &Opts) -> Result<Rack, String> {
    let t = o.t;
    let (m, foot, pad) = frame(o);
    let (wide, rows) = lines(o, pad);
    let long = rows[rows.len() - 1].y1;
    let top = |j: usize| foot + t + o.sink + j as f64 * o.rise;
    let (mut cuts, mut pieces, mut labels): (Vec<Multi>, Vec<Piece>, Vec<Label>) = (vec![], vec![], vec![]);
    for (j, r) in rows.iter().enumerate() {
        labels.extend(r.fields.iter().map(|f| Label { piece: pieces.len(), row: j, hole: f.0, field: [f.1[0], f.1[1] - r.y0, f.1[2], f.1[3] - r.y0] }));
        pieces.push(between(o, wide, r.y1 - r.y0, [m + r.y0, top(j) - t], 0.0, &drilled(&r.holes, r.y0), "bitTop", &mut cuts)?);
        let start = if o.front && j == 0 { t + 0.3 } else { 0.0 };
        pieces.push(between(o, wide, r.y1 - r.y0 - start, [m + r.y0 + start, top(j) - o.sink - t], 0.0, &[], "bitStop", &mut cuts)?);
    }
    let mut text = None;
    if o.front {
        let (p, b) = board(o, wide, m, foot, o.sink - 0.2, &mut cuts)?;
        text = Some((pieces.len(), b));
        pieces.push(p);
    }
    let depth = m + long + m;
    let mut e: Vec<XY> = vec![[0.0, 0.0], [depth, 0.0], [depth, top(rows.len() - 1) + m]];
    for j in (1..rows.len()).rev() {
        // die Stufe beginnt etwas vor ihrer Platte, dann bleibt vor dem Zapfenloch genug Holz
        let y = m + rows[j].y0 - 0.6 * t;
        e.extend([[y, top(j) + m], [y, top(j - 1) + m]]);
    }
    e.push([0.0, top(0) + m]);
    let w = wide + 2.0 * t;
    let size = [w, depth, top(rows.len() - 1) + m];
    pieces.push(sides(o, &e, (0.6 * m).min(0.4 * o.rise), w, depth, foot, cuts)?);
    Ok(Rack { pieces, holes: rows.iter().map(|r| r.holes.len()).sum(), size, text, labels })
}

/// kleinster Abstand der Reihen an der Wand: die Löcher einer Reihe, dann Platz bis zu den Platten darüber
pub fn least_wall(sink: f64, t: f64) -> f64 {
    sink + t + 12.0
}
/// Reihen übereinander, jede mit Lochplatte und Platte darunter; die Rückwand sitzt zwischen den Seiten, hat Löcher für Schrauben und trägt oben
/// den Namen
fn wall(o: &Opts) -> Result<Rack, String> {
    let t = o.t;
    if o.rise < least_wall(o.sink, t) - 1e-9 {
        return Err("rise".into());
    }
    let (m, foot, _) = frame(o);
    let (wide, rows) = lines(o, 0.0);
    let n = rows.len();
    // die vorderste Reihe hängt unten
    let deep = rows.iter().map(|r| r.y1 - r.y0).fold(0.0, f64::max).max(6.0 * t);
    let under = |j: usize| foot + j as f64 * o.rise;
    let (mut cuts, mut pieces, mut labels): (Vec<Multi>, Vec<Piece>, Vec<Label>) = (vec![], vec![], vec![]);
    for (j, r) in rows.iter().enumerate() {
        // schmale Reihen sitzen in der Mitte der Platte
        let add = (deep - (r.y1 - r.y0)) / 2.0;
        labels.extend(r.fields.iter().map(|f| Label { piece: pieces.len(), row: j, hole: f.0, field: [f.1[0], f.1[1] - r.y0 + add, f.1[2], f.1[3] - r.y0 + add] }));
        pieces.push(between(o, wide, deep, [m, under(j) + o.sink], 0.0, &drilled(&r.holes, r.y0 - add), "bitTop", &mut cuts)?);
        pieces.push(between(o, wide, deep, [m, under(j)], 0.0, &[], "bitStop", &mut cuts)?);
    }
    let strip = if o.front { 26.0 } else { 0.0 };
    // Rückwand über alles, steht hinter den Platten
    let top = under(n - 1) + o.sink + t + (0.55 * o.rise).max(24.0) + strip;
    let high = top - foot;
    let k = tabs(high, 90.0, t);
    let mut tn = tenons([wide, 0.0], [wide, high], &k, t);
    tn.extend(tenons([0.0, high], [0.0, 0.0], &k.iter().rev().map(|q| [high - q[1], high - q[0]]).collect::<Vec<_>>(), t));
    cuts.extend(mortises([m + deep + t / 2.0, foot], true, &k, t, o.play, o.tool));
    let r = 4.5f64.max(o.tool) / 2.0;
    let x = (0.12 * wide).clamp(r + 6.0, 60.0);
    // Schrauben oben über der letzten Reihe und unten im freien Feld über der ersten
    let mut screws: Vec<Multi> = vec![];
    for z in [top - foot - strip - 10.0 - r, o.sink + t + (o.rise - o.sink - t) / 2.0].iter().take(if n > 1 { 2 } else { 1 }) {
        screws.extend([x, wide - x].map(|x| area_of(circle([x, *z], r))));
    }
    let text = o.front.then(|| (pieces.len(), [10.0, high - strip + 1.0, wide - 10.0, high - 6.0]));
    pieces.push(Piece::new("bitBack", plate(with_tenons(rect(0.0, 0.0, wide, high), &tn, o.tool)?, &screws)?, vec![Place::front([t, m + deep + t, foot])]));
    let depth = m + deep + t + m;
    // die Seiten sind oben hinten so hoch wie die Rückwand und fallen nach vorn ab
    let low = under(n - 1) + o.sink + t + m;
    let e: Vec<XY> = vec![[0.0, 0.0], [depth, 0.0], [depth, top + 0.6 * m], [depth - t - 2.2 * m, top + 0.6 * m], [0.0, low]];
    let size = [wide + 2.0 * t, depth, top + 0.6 * m];
    pieces.push(sides(o, &e, 0.6 * m, size[0], depth, foot, cuts)?);
    Ok(Rack { pieces, holes: rows.iter().map(|r| r.holes.len()).sum(), size, text, labels })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn row(d: f64, n: usize, step: f64) -> Row {
        Row { d, n, step }
    }
    fn defaults() -> Opts {
        Opts { kind: "desk".into(), rows: vec![row(3.175, 8, 0.0), row(6.0, 6, 0.0), row(8.0, 5, 0.0)], fit: 0.3, web: 12.0, lab: 5.0, sink: 25.0, tilt: 25.0, rise: 20.0, t: 4.0, front: true, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_rack_goes_together() {
        for kind in KINDS {
            for tilt in [0.0, 25.0, 50.0] {
                if tilt > 0.0 && kind != "desk" {
                    continue;
                }
                for (rows, web, lab, sink, rise, t, tool) in [
                    (defaults().rows, 12.0, 5.0, 25.0, 20.0, 4.0, 0.0),
                    (vec![row(1.0, 19, 0.5)], 6.0, 4.0, 20.0, 20.0, 3.0, 0.0),
                    (vec![row(41.0, 2, 0.0), row(1.0, 10, 1.0), row(12.7, 3, 0.0), row(6.35, 1, 0.0)], 9.0, 0.0, 30.0, 12.0, 6.0, 3.0),
                ] {
                    for front in [true, false] {
                        let rise = if kind == "wall" { least_wall(sink, t) } else { rise };
                        let o = Opts { kind: kind.into(), rows: rows.clone(), web, lab, sink, rise, t, tool, tilt, front, ..defaults() };
                        let r = rack(&o).unwrap();
                        let name = format!("{kind} {tilt} {} {t} {front}", rows.len());
                        assert_eq!(clash(&r.pieces, t, 0.03), None, "{name}");
                        assert_eq!(r.holes, rows.iter().map(|r| r.n).sum::<usize>(), "{name}");
                        for p in &r.pieces {
                            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                            let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                            assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                        }
                        // Schrift und Name stehen im Holz, nie auf einem Loch
                        let fields = r.labels.iter().map(|l| (l.piece, l.field)).chain(r.text);
                        for (i, q) in fields {
                            for k in 0..=10 {
                                let x = q[0] + (q[2] - q[0]) * k as f64 / 10.0;
                                assert!([q[1], q[3]].iter().all(|y| inside(&r.pieces[i].area, x, *y)), "{name}: {q:?}");
                            }
                        }
                        assert_eq!(r.labels.is_empty(), lab == 0.0);
                    }
                }
            }
        }
    }
    /// ein Schaft in jedem Loch: `sink` tief trifft er die Platte ohne Löcher, vorher nichts
    #[test]
    fn every_shank_stands_at_the_same_depth() {
        for kind in KINDS {
            let o = Opts { kind: kind.into(), t: 5.0, rise: if kind == "wall" { 60.0 } else { 20.0 }, ..defaults() };
            let r = rack(&o).unwrap();
            let tops: Vec<&Piece> = r.pieces.iter().filter(|p| p.name == "bitTop").collect();
            let mut seen = 0;
            for p in tops {
                let at = p.at[0];
                for h in &p.area[0][1..] {
                    let c = crate::flatkit::span(&vec![vec![h.clone()]]);
                    let (mx, my, rad) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0, (c[2] - c[0]) / 2.0 - 0.2);
                    // Punkte am Rand des Schafts, von der Oberseite nach unten
                    for q in circle([mx, my], rad).iter().step_by(3) {
                        let hit = |deep: f64| {
                            let w = at.at(q[0], q[1], o.t - deep);
                            r.pieces.iter().flat_map(|p| p.at.iter().map(move |a| (p, a))).any(|(p, a)| { let l = a.back(w); l[2] > 0.01 && l[2] < o.t - 0.01 && inside(&p.area, l[0], l[1]) })
                        };
                        assert!((0..250).all(|k| !hit(k as f64 / 10.0)), "{kind}: something in the way");
                        assert!(hit(o.sink + 0.1), "{kind}: no floor below {q:?}");
                    }
                    seen += 1;
                }
            }
            assert_eq!(seen, 19, "{kind}");
        }
    }
    #[test]
    fn rows_from_text() {
        let (r, bad) = rows("8 x 3,175\n19x1+0.5 ; 6 × 15,5 ER16\n\nviele\n0 x 5\n31 x 5\n30 x 5 + 5\n2 x");
        assert_eq!(r, [(row(3.175, 8, 0.0), String::new()), (row(1.0, 19, 0.5), String::new()), (row(15.5, 6, 0.0), "ER16".into())]);
        assert_eq!(bad, ["viele", "0 x 5", "31 x 5", "30 x 5 + 5", "2 x"]);
        let (r, bad) = rows(&"1 x 6\n".repeat(14));
        assert_eq!((r.len(), bad.len()), (12, 2));
        assert_eq!(rows("3 x 1/4").0[0].1, "/4");
    }
    /// von Hand: 8 · (3,175 + 0,3) + 9 · 12 = 135,8; 6 · 6,3 + 7 · 12 = 121,8; 5 · 8,3 + 6 · 12 = 113,5 → 135,8 und zwei Seiten
    #[test]
    fn sizes_by_hand() {
        let r = rack(&Opts { kind: "stairs".into(), ..defaults() }).unwrap();
        assert!((r.size[0] - 143.8).abs() < 1e-9, "{:?}", r.size);
        // Füße 8 + Platte 4 + 25 tief + zwei Stufen 40 + Rand 5
        assert!((r.size[2] - 82.0).abs() < 1e-9, "{:?}", r.size);
        // Reihen: 6 + (6 + 5 + 3,475 + 6) + (17 + 6,3) + (17 + 8,3) + 6, dazu 5 vorn und hinten
        assert!((r.size[1] - (6.0 + 20.475 + 23.3 + 25.3 + 6.0 + 10.0)).abs() < 1e-9, "{:?}", r.size);
        // 25 tief bei 4 mm: sieben Lagen und der Boden
        let b = rack(&Opts { kind: "block".into(), ..defaults() }).unwrap();
        assert_eq!((b.pieces[1].at.len(), b.size[2]), (6, 32.0));
        assert_eq!(row(1.0, 4, 0.5).sizes(), [1.0, 1.5, 2.0, 2.5]);
        assert!(rack(&Opts { rows: vec![], ..defaults() }).is_err());
        // an der Wand: jede Reihe 80 mm über der davor, zu dicht geht nicht
        let w = rack(&Opts { kind: "wall".into(), rise: 80.0, ..defaults() }).unwrap();
        let z: Vec<f64> = w.pieces.iter().filter(|p| p.name == "bitTop").map(|p| p.at[0].o[2]).collect();
        assert_eq!(z, [33.0, 113.0, 193.0]);
        assert!(rack(&Opts { kind: "wall".into(), rise: 40.0, ..defaults() }).is_err());
    }
}
