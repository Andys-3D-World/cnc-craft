//! WERKSTATT-LEHREN: flache Helfer zum Anzeichnen und Messen, die Maße stehen graviert darauf.
//! * „corners“: Platten mit vier verschieden runden Ecken zum Anzeichnen und Fräsen
//! * „radii“: Blätter mit Rundung und Kehle zum Prüfen vorhandener Radien
//! * „angles“: Dreiecke für Sägeblatt und Anschlag
//! * „heights“: Kerben für die Höhe von Sägeblatt und Fräser
//! * „drills“: Lochplatte, die zeigt, wie dick ein Bohrer oder eine Schraube ist
//! * „centre“: Zentrierwinkel für runde und eckige Stirnflächen
//! * „pins“: Bohrschablone für Lochreihen mit Anschlag
use crate::flatkit::{area_of, circle, filleted, rect, round_rect, span};
use crate::kit::{plate, Piece, Place};
use crate::polyclip::Multi;
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

pub const KINDS: [&str; 7] = ["corners", "radii", "angles", "heights", "drills", "centre", "pins"];
/// so viele Maße nimmt die Liste an
pub const MOST: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Radien, Winkel, Höhen oder Ø der Löcher
    pub values: Vec<f64>,
    /// Winkel: lange Seite; Zentrierwinkel: größter Ø; Lochplatte: Breite
    pub size: f64,
    /// Bohrschablone: Zahl der Löcher, Abstand, Abstand von der Kante, Ø
    pub n: usize,
    pub pitch: f64,
    pub edge: f64,
    pub hole: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
/// ein graviertes Maß: Teil, Feld, Zahl und was dahinter steht
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub piece: usize,
    pub field: [f64; 4],
    pub value: f64,
    pub unit: &'static str,
}
#[derive(Clone, Debug, Default)]
pub struct Gauge {
    pub pieces: Vec<Piece>,
    pub labels: Vec<Label>,
    /// Maße, für die der Fräser zu dick ist
    pub left: Vec<f64>,
}

/// kleinstes und größtes Maß je Art
pub fn limits(kind: &str) -> [f64; 2] {
    match kind {
        "corners" => [1.0, 150.0],
        "radii" => [1.0, 80.0],
        "angles" => [10.0, 80.0],
        "heights" => [1.0, 80.0],
        _ => [0.5, 40.0],
    }
}
/// Maße aus Text, getrennt durch Leerzeichen, Semikolon oder Zeile, auch mit Komma. Zurück: Maße und alles, was nicht geht
pub fn values(text: &str, [low, high]: [f64; 2]) -> (Vec<f64>, Vec<String>) {
    let (mut out, mut bad) = (vec![], vec![]);
    for w in text.split(|c: char| c.is_whitespace() || c == ';').map(|w| w.trim_end_matches([',', '.', '°'])).filter(|w| !w.is_empty()) {
        match w.replace(',', ".").parse::<f64>().ok().filter(|v| (low..=high).contains(v) && out.len() < MOST) {
            Some(v) if out.contains(&v) => {}
            Some(v) => out.push(v),
            None => bad.push(w.to_string()),
        }
    }
    (out, bad)
}

fn hits(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] + 1.0 && b[0] < a[2] + 1.0 && a[1] < b[3] + 1.0 && b[1] < a[3] + 1.0
}
/// Teile in Reihen auf den Tisch legen, etwa so breit wie hoch
fn lay(list: &mut [Piece]) {
    let size = |p: &Piece| { let b = span(&p.area); (b, [b[2] - b[0] + 10.0, b[3] - b[1] + 10.0]) };
    let wide = (list.iter().map(|p| size(p).1).map(|s| s[0] * s[1]).sum::<f64>() * 1.4).sqrt().max(list.iter().map(|p| size(p).1[0]).fold(0.0, f64::max));
    let (mut at, mut high) = ([0.0, 0.0], 0.0_f64);
    for p in list.iter_mut() {
        let (b, s) = size(p);
        if at[0] > 0.0 && at[0] + s[0] > wide + 1e-6 {
            at = [0.0, at[1] - high];
            high = 0.0;
        }
        p.at = vec![Place::flat([at[0] - b[0], at[1] - b[3], 0.0])];
        at[0] += s[0];
        high = high.max(s[1]);
    }
}

pub fn gauge(o: &Opts) -> Result<Gauge, String> {
    if !(o.t > 0.0) {
        return Err("small".into());
    }
    match o.kind.as_str() {
        "centre" => return centre(o),
        "pins" => return pins(o),
        _ if o.values.is_empty() => return Err("empty".into()),
        _ => {}
    }
    let mut out = Gauge::default();
    match o.kind.as_str() {
        "corners" => corners(o, &mut out)?,
        "radii" => radii(o, &mut out)?,
        "angles" => angles(o, &mut out),
        "heights" => heights(o, &mut out)?,
        _ => drills(o, &mut out)?,
    }
    lay(&mut out.pieces);
    Ok(out)
}

fn corners(o: &Opts, out: &mut Gauge) -> Result<(), String> {
    for (i, four) in o.values.chunks(4).enumerate() {
        let r = |k: usize| four.get(k % 4).copied().unwrap_or(0.0);
        let s = (0..4).map(|k| r(k) + r(k + 1) + 10.0).fold(64.0, f64::max);
        let ring = filleted(&[([0.0, 0.0], r(0)), ([s, 0.0], r(1)), ([s, s], r(2)), ([0.0, s], r(3))]);
        out.pieces.push(Piece::new("wsgCorners", plate(area_of(ring), &[area_of(circle([s / 2.0, s / 2.0], 5.0))])?, vec![]));
        for (k, v) in four.iter().enumerate() {
            // auf der Diagonale hinter dem Bogen
            let a = (1.0 - FRAC_1_SQRT_2) * v + 4.0;
            let (x, y) = (if k == 1 || k == 2 { s - a - 17.0 } else { a }, if k > 1 { s - a - 8.0 } else { a });
            out.labels.push(Label { piece: i, field: [x, y, x + 17.0, y + 8.0], value: *v, unit: "" });
        }
    }
    Ok(())
}

fn radii(o: &Opts, out: &mut Gauge) -> Result<(), String> {
    for v in &o.values {
        // unten links die Rundung, oben rechts die Kehle mit einem geraden Stück an beiden Seiten
        let a = (v + 8.0).max(16.0);
        let b = (v + 6.0).max(15.0);
        let w = a + b;
        let ring = filleted(&[([0.0, 0.0], *v), ([w, 0.0], 1.5), ([w, b], 0.0), ([b, b], v.max(o.tool / 2.0)), ([b, w], 0.0), ([0.0, w], 1.5)]);
        out.labels.push(Label { piece: out.pieces.len(), field: [b + 0.5, b / 2.0 - 4.0, w - 2.5, b / 2.0 + 4.0], value: *v, unit: "" });
        out.pieces.push(Piece::new("wsgRadius", plate(area_of(ring), &[area_of(circle([b / 2.0, w - b / 2.0], 2.5))])?, vec![]));
        if *v < o.tool / 2.0 {
            out.left.push(*v);
        }
    }
    Ok(())
}

fn angles(o: &Opts, out: &mut Gauge) {
    let mut done: Vec<f64> = vec![];
    for v in &o.values {
        // ein Dreieck zeigt den Winkel und den Rest bis 90 Grad
        let v = v.min(90.0 - v);
        if done.iter().any(|d| (d - v).abs() < 1e-9) {
            continue;
        }
        done.push(v);
        let (b, tan) = (o.size, v.to_radians().tan());
        let h = b * tan;
        let i = out.pieces.len();
        // die spitzen Ecken etwas gebrochen, sonst brechen sie von selbst ab
        out.pieces.push(Piece::new("wsgAngle", area_of(filleted(&[([0.0, 0.0], 1.0), ([b, 0.0], 0.0), ([b, h], 1.0)])), vec![]));
        let (lw, lh) = (20.0, 7.0);
        let x = (3.0 + lh + 2.5) / tan;
        let first = [x, 3.0, x + lw, 3.0 + lh];
        let fits = first[2] < b - 3.0;
        if fits {
            out.labels.push(Label { piece: i, field: first, value: v, unit: "°" });
        }
        let y = (b - 3.0 - lw) * tan - 2.5;
        let second = [b - 3.0 - lw, y - lh, b - 3.0, y];
        if y - lh > 2.5 && !(fits && hits(&first, &second)) && v < 45.0 {
            out.labels.push(Label { piece: i, field: second, value: 90.0 - v, unit: "°" });
        }
    }
}

/// Breite einer Kerbe: Fräser mit Schaft und Sägeblätter passen hinein
const NOTCH: f64 = 18.0;
fn heights(o: &Opts, out: &mut Gauge) -> Result<(), String> {
    let land = (2.0 * o.t).max(8.0);
    for (i, list) in o.values.chunks(12).enumerate() {
        // die eine Hälfte unten, die andere oben
        let half = list.len().div_ceil(2);
        let (low, up) = list.split_at(half);
        let deep = |l: &[f64]| l.iter().copied().fold(0.0, f64::max);
        let (w, h) = (half as f64 * (NOTCH + land) + land, deep(low) + deep(up) + if up.is_empty() { 18.0 } else { 26.0 });
        let r = 1.0_f64.max(o.tool / 2.0);
        let mut holes: Vec<Multi> = vec![];
        for (row, l) in [low, up].iter().enumerate() {
            for (k, v) in l.iter().enumerate() {
                let x = land + k as f64 * (NOTCH + land);
                let rr = r.min(0.9 * v);
                let q = filleted(&[([x, -5.0], 0.0), ([x + NOTCH, -5.0], 0.0), ([x + NOTCH, *v], rr), ([x, *v], rr)]);
                let y = v + 2.5;
                // oben dieselbe Kerbe auf dem Kopf
                let (q, y) = if row == 1 { (q.into_iter().map(|p| [p[0], h - p[1]]).rev().collect(), h - y - 8.0) } else { (q, y) };
                holes.push(area_of(q));
                out.labels.push(Label { piece: i, field: [x - 1.0, y, x + NOTCH + 1.0, y + 8.0], value: *v, unit: "" });
            }
        }
        out.pieces.push(Piece::new("wsgHeights", plate(area_of(round_rect(0.0, 0.0, w, h, 1.5)), &holes)?, vec![]));
    }
    Ok(())
}

fn drills(o: &Opts, out: &mut Gauge) -> Result<(), String> {
    let list: Vec<f64> = o.values.iter().copied().filter(|v| v + o.play >= o.tool).collect();
    out.left = o.values.iter().copied().filter(|v| v + o.play < o.tool).collect();
    if list.is_empty() {
        return Err("tool".into());
    }
    // Reihen, so breit wie gewünscht; unter jedem Loch steht das Maß
    let cell = |d: f64| (d + 7.0).max(15.0);
    let wide = o.size.max(list.iter().map(|d| cell(*d)).fold(0.0, f64::max) + 6.0) - 6.0;
    let mut rows: Vec<Vec<f64>> = vec![vec![]];
    for d in list {
        if rows.last().is_some_and(|r| !r.is_empty() && r.iter().map(|d| cell(*d)).sum::<f64>() + cell(d) > wide + 1e-9) {
            rows.push(vec![]);
        }
        rows.last_mut().unwrap().push(d);
    }
    let used = rows.iter().map(|r| r.iter().map(|d| cell(*d)).sum::<f64>()).fold(0.0, f64::max);
    let high = |r: &[f64]| r.iter().copied().fold(0.0, f64::max) + 14.0;
    let h = rows.iter().map(|r| high(r)).sum::<f64>() + 5.0;
    let (mut y, mut holes) = (h - 5.0, vec![]);
    for r in &rows {
        let big = high(r) - 14.0;
        // die Reihe über die ganze Breite verteilen
        let more = (used - r.iter().map(|d| cell(*d)).sum::<f64>()) / r.len() as f64;
        let more = if r.len() * 2 > rows[0].len() { more } else { 0.0 };
        let mut x = 3.0;
        for d in r {
            let c = cell(*d) + more;
            holes.push(area_of(circle([x + c / 2.0, y - big / 2.0], (d + o.play) / 2.0)));
            out.labels.push(Label { piece: 0, field: [x + c / 2.0 - 6.5, y - big - 9.0, x + c / 2.0 + 6.5, y - big - 2.5], value: *d, unit: "" });
            x += c;
        }
        y -= high(r);
    }
    out.pieces = vec![Piece::new("wsgDrills", plate(area_of(round_rect(0.0, 0.0, used + 6.0, h, 4.0)), &holes)?, vec![])];
    Ok(())
}

/// Lineal auf der Winkelhalbierenden eines rechten Winkels, darunter zwei Leisten als Anschlag
fn centre(o: &Opts) -> Result<Gauge, String> {
    let (d, t) = (o.size, o.t);
    if d < 15.0 {
        return Err("small".into());
    }
    let f = (3.0 * t).max(14.0);
    let long = d / 2.0 + 10.0;
    let (bw, l) = ((3.0 * t).max(14.0), 1.05 * d);
    let k = FRAC_1_SQRT_2;
    // Arme: `s` am Arm entlang, `w` nach außen
    let right = |s: f64, w: f64| [k * (s + w), k * (s - w)];
    let left = |s: f64, w: f64| [-k * (s + w), k * (s - w)];
    let mut ring = vec![([0.0, -f * SQRT_2], 0.4 * f), (right(long, f), 3.0), (right(long, 0.0), 1.0)];
    if l > bw + 6.0 {
        ring.extend([([bw, bw], 4.0), ([bw, l], 4.0)]);
    }
    ring.extend([([0.0, l], 0.0), ([0.0, 0.0], 0.0), (left(long, 0.0), 1.0), (left(long, f), 3.0)]);
    let top = Piece::new("wsgCentre", area_of(filleted(&ring)), vec![Place::flat([0.0, 0.0, t])]);
    // die Leisten lassen in der Ecke etwas Platz für Späne
    let bar = area_of(round_rect(0.0, 0.0, long - 3.0, f, 1.0));
    let (a, b) = (right(3.0, f), left(long, f));
    let bars = Piece::new("wsgFence", bar, vec![Place { o: [a[0], a[1], 0.0], u: [k, k, 0.0], v: [-k, k, 0.0] }, Place { o: [b[0], b[1], 0.0], u: [k, -k, 0.0], v: [k, k, 0.0] }]);
    let mut out = Gauge { pieces: vec![top, bars], ..Default::default() };
    // größter Ø unten in der Ecke
    let y = -0.62 * f;
    out.labels.push(Label { piece: 0, field: [-0.42 * f, y - 0.2 * f, 0.42 * f, y + 0.24 * f], value: d, unit: "" });
    Ok(out)
}

fn pins(o: &Opts) -> Result<Gauge, String> {
    let (t, d) = (o.t, o.hole + o.play);
    let n = o.n.max(2);
    if o.pitch < o.hole + 6.0 || o.edge < d / 2.0 + 3.0 {
        return Err("small".into());
    }
    if d < o.tool {
        return Err("tool".into());
    }
    let stop = (3.0 * t).max(15.0);
    let (w, over) = (n as f64 * o.pitch, (d / 2.0 + 8.0).max(14.0));
    // das erste und letzte Loch liegen einen halben Abstand vom Ende: so lässt sich die Reihe fortsetzen
    let x = |i: usize| (i as f64 + 0.5) * o.pitch;
    let holes: Vec<Multi> = (0..n).map(|i| area_of(circle([x(i), o.edge], d / 2.0))).collect();
    let top = Piece::new("wsgPins", plate(rect(0.0, -stop, w, o.edge + over), &holes)?, vec![Place::flat([0.0, 0.0, t])]);
    let bar = Piece::new("wsgFence", rect(0.0, 0.0, w, stop), vec![Place::flat([0.0, -stop, 0.0])]);
    let mut out = Gauge { pieces: vec![top, bar], ..Default::default() };
    let r = (o.pitch / 2.0 - 1.0).min(7.0);
    let labels = (0..n).map(|i| Label { piece: 0, field: [x(i) - r, -stop / 2.0 - 4.0, x(i) + r, -stop / 2.0 + 4.0], value: (i + 1) as f64, unit: "" });
    out.labels.extend(labels);
    Ok(out)
}

pub fn preset(kind: &str) -> Opts {
    let values: &[f64] = match kind {
        "corners" => &[5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0],
        "radii" => &[3.0, 5.0, 8.0, 10.0, 15.0, 20.0],
        "angles" => &[15.0, 22.5, 30.0, 45.0],
        "heights" => &[3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 18.0, 20.0],
        "drills" => &[1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0],
        _ => &[],
    };
    let size = if kind == "drills" { 130.0 } else { 100.0 };
    Opts { kind: kind.into(), values: values.to_vec(), size, n: 8, pitch: 32.0, edge: 37.0, hole: 5.0, t: 4.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{sheet, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_gauge_is_whole_and_every_number_has_wood_under_it() {
        for kind in KINDS {
            for (t, tool, size) in [(4.0, 0.0, 100.0), (3.0, 1.0, 60.0), (6.0, 3.0, 180.0), (9.0, 6.0, 250.0)] {
                let o = Opts { t, tool, size, hole: 8.0, ..preset(kind) };
                let name = format!("{kind} {t} {tool} {size}");
                let s = gauge(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                for q in &s.pieces {
                    assert_eq!((q.area.len(), q.at.len()), (1, if q.name == "wsgFence" && kind == "centre" { 2 } else { 1 }), "{name} {}", q.name);
                    let th = thinnest(&q.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 2.0, "{name} {}: {th:?}", q.name);
                }
                assert!(!s.labels.is_empty(), "{name}");
                for l in &s.labels {
                    let b = l.field;
                    for k in 0..=12 {
                        for j in 0..=6 {
                            let p = [b[0] + (b[2] - b[0]) * k as f64 / 12.0, b[1] + (b[3] - b[1]) * j as f64 / 6.0];
                            assert!(inside(&s.pieces[l.piece].area, p[0], p[1]), "{name} {}: {p:?} {b:?}", l.value);
                        }
                    }
                }
                for (i, a) in s.labels.iter().enumerate() {
                    assert!(s.labels[..i].iter().all(|b| a.piece != b.piece || !(a.field[0] < b.field[2] && b.field[0] < a.field[2] && a.field[1] < b.field[3] && b.field[1] < a.field[3])), "{name}: {a:?}");
                }
            }
        }
        assert_eq!(gauge(&Opts { values: vec![], ..preset("radii") }).unwrap_err(), "empty");
        let s = gauge(&Opts { tool: 3.0, ..preset("drills") }).unwrap();
        assert_eq!((s.left, s.labels.len()), (vec![1.0, 1.5, 2.0, 2.5], 14));
    }
    #[test]
    fn numbers_from_text() {
        assert_eq!(values("5, 10, 22,5; 30°\n5 abc 500 -3", [1.0, 80.0]), (vec![5.0, 10.0, 22.5, 30.0], vec!["abc".into(), "500".into(), "-3".into()]));
        assert_eq!(values(&(1..40).map(|i| format!("{i} ")).collect::<String>(), [1.0, 80.0]).0.len(), MOST);
    }
    /// Mitte finden: ein Kreis mit beliebigem Ø, der beide Leisten berührt, hat seine Mitte auf der Kante des Lineals
    #[test]
    fn the_ruler_runs_through_every_centre() {
        let s = gauge(&preset("centre")).unwrap();
        let ring = &s.pieces[0].area[0][0];
        assert!(ring.iter().any(|q| q[0].abs() < 1e-9 && (q[1] - 105.0).abs() < 1e-9) && ring.iter().any(|q| q[0].abs() < 1e-9 && q[1].abs() < 1e-9));
        for d in [15.0, 60.0, 100.0] {
            // Mitte (0, d/2 · √2): Abstand zu beiden Leisten genau d/2, und der Berührpunkt liegt auf der Leiste
            let c = [0.0, d / 2.0 * SQRT_2];
            for p in &s.pieces[1].at {
                let mut near = f64::MAX;
                for r in s.pieces[1].area.iter().flatten() {
                    for i in 0..r.len() {
                        let (a, b) = (p.at(r[i][0], r[i][1], 0.0), p.at(r[(i + 1) % r.len()][0], r[(i + 1) % r.len()][1], 0.0));
                        let (e, q) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
                        let k = ((q[0] * e[0] + q[1] * e[1]) / (e[0] * e[0] + e[1] * e[1])).clamp(0.0, 1.0);
                        near = near.min((q[0] - k * e[0]).hypot(q[1] - k * e[1]));
                    }
                }
                assert!((near - d / 2.0).abs() < 1e-6, "{d}: {near}");
            }
        }
    }
    /// von Hand: 8 Löcher im Abstand 32 ergeben 256 mm; das Dreieck mit 30 Grad ist 100 breit und 57,7 hoch
    #[test]
    fn sizes_by_hand() {
        let w = |k: &str, i: usize| { let b = span(&gauge(&preset(k)).unwrap().pieces[i].area); [b[2] - b[0], b[3] - b[1]] };
        assert_eq!(w("pins", 0), [256.0, 15.0 + 37.0 + 14.0]);
        assert!((w("angles", 2)[1] - 57.735).abs() < 0.8);
        // Ecken 25, 30, 40, 50: das größte Paar ist 90 und 10 Abstand
        assert_eq!(w("corners", 1), [100.0, 100.0]);
        // 5 Kerben je 18 und 6 Stege je 8; 8 und 20 tief und 26 für die Zahlen
        assert_eq!(w("heights", 0), [138.0, 54.0]);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut l = vec![];
        for k in KINDS {
            let s = gauge(&preset(k)).unwrap();
            for (i, p) in s.pieces.iter().enumerate() {
                l.push((p.area.clone(), s.labels.iter().filter(|q| q.piece == i).flat_map(|q| rect(q.field[0], q.field[1], q.field[2], q.field[3])).collect()));
            }
        }
        sheet("look.svg", &l);
    }
}
