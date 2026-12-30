//! MESSLATTE FÜR KINDER: lange Leiste mit Zentimeter-Strichen, Zahlen, Motiven und Namen. Sie ist in Stücke geteilt, die mit runden
//! Zapfen (wie beim Puzzle) ineinandergreifen, damit sie auf ein kleines Bett passt. Alle Rundungen sind für den Fräser groß genug.
//! Zeichnung je Stück: x nach rechts, y nach oben, 0 = Unterkante des Stücks.
use crate::flatkit::{area_of, circle, cut, XY};
use crate::kit::{Piece, Place};
use crate::nameconnect::ScoreLine;
use std::f64::consts::PI;

/// die ersten drei gerade hier, die anderen aus growthtop.rs
pub const TOPS: [&str; 11] = ["round", "house", "straight", "pencil", "rocket", "castle", "cat", "gothic", "wave", "steps", "bear"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Skala in cm über dem Boden
    pub from: f64,
    pub to: f64,
    pub w: f64,
    pub t: f64,
    pub parts: usize,
    pub top: String,
    pub play: f64,
    pub screw: f64,
    pub tool: f64,
}
/// Platz für etwas Graviertes: Stück und Rechteck auf dem Stück
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub piece: usize,
    pub at: [f64; 4],
    /// Zahl in cm
    pub cm: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Growth {
    /// von unten nach oben
    pub pieces: Vec<Piece>,
    pub numbers: Vec<Spot>,
    pub motifs: Vec<Spot>,
    pub name: Option<Spot>,
    /// längstes Stück, Höhe im Ganzen
    pub long: f64,
    pub high: f64,
}

/// Trennlinie mit einem runden Zapfen bei `x`, von links nach rechts; `p` = Abstand zur Linie des unteren Stücks
fn knob(x: f64, y: f64, r: f64, w: f64, p: f64) -> Vec<XY> {
    // Kopf: Radius r, Mitte 1,35 r über der Linie; links und rechts Hohlkehlen mit halbem Radius, die Linie und Kopf berühren
    let (f, c) = (0.5 * r, 1.35 * r);
    let a = ((r + f).powi(2) - (c - f).powi(2)).sqrt();
    let turn = (c - f).atan2(a);
    let n = 24;
    let mut v: Vec<XY> = vec![[0.0, y + p]];
    let arc = |v: &mut Vec<XY>, o: XY, q: f64, a0: f64, a1: f64| (0..=n).for_each(|i| { let s = a0 + (a1 - a0) * i as f64 / n as f64; v.push([o[0] + q * s.cos(), o[1] + q * s.sin()]) });
    // links: von der Linie (unten) gegen den Uhrzeiger bis zum Berührpunkt mit dem Kopf
    arc(&mut v, [x - a, y + f], f - p, -PI / 2.0, turn);
    // Kopf im Uhrzeigersinn oben herum
    arc(&mut v, [x, y + c], r + p, PI + turn, -turn);
    arc(&mut v, [x + a, y + f], f - p, PI - turn, 1.5 * PI);
    v.push([w, y + p]);
    v
}
/// höchste Stelle des Zapfens über der Trennlinie
fn knob_high(r: f64) -> f64 {
    2.35 * r
}

/// `n` Trennstellen aus `at` so, dass das längste Stück möglichst kurz wird (damit es auf ein kleines Bett passt), bei
/// Gleichstand möglichst gleich lange. `high` = ganze Höhe, `knob` = Zapfen über jeder Trennung
fn best_splits(at: &[f64], n: usize, high: f64, knob: f64) -> Vec<f64> {
    let n = n.min(at.len());
    if n == 0 {
        return vec![];
    }
    let better = |a: (f64, f64), b: (f64, f64)| a.0 < b.0 - 1e-9 || (a.0 < b.0 + 1e-9 && a.1 < b.1 - 1e-9);
    // best[i] = (längstes Stück, Summe der Quadrate, Trennstellen) mit der letzten Trennung bei at[i]
    let mut best: Vec<Option<(f64, f64, Vec<f64>)>> = at.iter().map(|y| Some((y + knob, (y + knob).powi(2), vec![*y]))).collect();
    for _ in 1..n {
        best = (0..at.len())
            .map(|i| {
                let mut b: Option<(f64, f64, Vec<f64>)> = None;
                for q in best[..i].iter().flatten() {
                    let l = at[i] - q.2[q.2.len() - 1] + knob;
                    let v = (q.0.max(l), q.1 + l * l);
                    if b.as_ref().is_none_or(|b| better(v, (b.0, b.1))) {
                        b = Some((v.0, v.1, q.2.iter().copied().chain([at[i]]).collect()));
                    }
                }
                b
            })
            .collect();
    }
    let end = |q: &(f64, f64, Vec<f64>)| { let l = high - q.2[q.2.len() - 1]; (q.0.max(l), q.1 + l * l) };
    best.into_iter().flatten().reduce(|a, b| if better(end(&b), end(&a)) { b } else { a }).map(|b| b.2).unwrap_or_default()
}

pub fn growth(o: &Opts) -> Result<Growth, String> {
    let (w, from, to) = (o.w, o.from.min(o.to - 10.0), o.to);
    let scale = (to - from) * 10.0;
    // oben: Platz über der höchsten Zahl und für den Namen
    let head = 0.16 * w + 12.0;
    let more = crate::growthtop::crown(&o.top, w, o.tool);
    let crown = match (o.top.as_str(), &more) { ("round", _) => 0.5 * w, ("house", _) => 0.45 * w, (_, Some(c)) => c.high, _ => 0.0 };
    let field = 0.42 * w;
    let body = scale + head + field;
    let high = body + crown;
    let mut out = Growth { high, ..Default::default() };
    // Zapfen rechts, zwischen zwei Motiven: Trennung 7,2 cm hinter einer Zehnerzahl
    let r = (0.1 * w).min(15.0).max(o.tool + 0.4).max(5.0).min(0.2 * w);
    let kx = 0.72 * w;
    let splits = best_splits(&(0..30).map(|k| (((from / 10.0).floor() + k as f64) * 10.0 + 7.2 - from) * 10.0).filter(|y| *y > 95.0 && *y < scale - 10.0).collect::<Vec<_>>(), o.parts.clamp(1, 12) - 1, high, knob_high(r));
    let n = splits.len() + 1;
    for i in 0..n {
        let y0 = if i == 0 { 0.0 } else { splits[i - 1] };
        let mut ring: Vec<XY> = if i == 0 { vec![[0.0, 0.0], [w, 0.0]] } else { knob(kx, y0, r, w, o.play.min(0.2 * r)) };
        if i + 1 < n {
            let mut e = knob(kx, splits[i], r, w, 0.0);
            e.reverse();
            ring.extend(e);
        } else {
            ring.push([w, body]);
            match (o.top.as_str(), &more) {
                ("round", _) => ring.extend((1..48).map(|k| PI * k as f64 / 48.0).map(|a| [w / 2.0 + w / 2.0 * a.cos(), body + w / 2.0 * a.sin()])),
                ("house", _) => ring.push([w / 2.0, body + crown]),
                (_, Some(c)) => ring.extend(c.ring.iter().map(|q| [q[0], q[1] + body])),
                _ => {}
            }
            ring.push([0.0, body]);
        }
        let ring: Vec<XY> = ring.iter().map(|q| [q[0], q[1] - y0]).collect();
        let end = if i + 1 < n { splits[i] } else { body };
        let len = end - y0;
        // Schrauben: je Stück unten und oben, am rechten Rand
        let q = (o.screw * 1.5 + 3.0).max(7.0);
        let mut area = area_of(ring);
        if o.screw > 0.0 {
            let s = (o.screw / 2.0).max(o.tool / 2.0);
            // ganz oben sitzt sie unter dem Namen, nicht darin
            let up = if i + 1 < n { len - 18.0 } else { scale + head / 2.0 - y0 };
            let holes: Vec<_> = [18.0, up].iter().map(|y| area_of(circle([w - q, *y], s))).collect();
            area = cut(area, &holes)?;
        }
        let mut p = Piece::new("growthPart", area, vec![Place::front([0.0, 0.0, y0])]);
        out.long = out.long.max(len + if i + 1 < n { knob_high(r) } else { crown });
        // Striche: jeder Zentimeter, länger bei 5 und 10
        for k in 0..=((to - from).round() as i64) {
            let (cm, y) = (from + k as f64, k as f64 * 10.0);
            if y < y0 - 1e-9 || y > end + 1e-9 || (k == 0 && i == 0) {
                continue;
            }
            let c = (cm.round() as i64).rem_euclid(10);
            let l = w * match c { 0 => 0.3, 5 => 0.2, _ => 0.12 };
            p.lines.push(ScoreLine { pts: vec![[1.0, y - y0], [l, y - y0]], closed: false });
            if c == 0 {
                out.numbers.push(Spot { piece: i, at: [0.33 * w, y - y0 - 0.08 * w, 0.58 * w, y - y0 + 0.08 * w], cm });
            }
            if c == 5 && y + 0.15 * w < scale {
                let h = (0.125 * w).min(20.0);
                out.motifs.push(Spot { piece: i, at: [kx - h, y - y0 - h, kx + h, y - y0 + h], cm });
            }
        }
        if i + 1 == n {
            p.lines.extend(more.iter().flat_map(|c| &c.lines).map(|l| ScoreLine { pts: l.iter().map(|q| [q[0], q[1] + body - y0]).collect(), closed: false }));
            let y = scale + head - y0;
            // unter Rundung und Dach, oben mit etwas Rand
            out.name = Some(Spot { piece: i, at: [0.1 * w, y, 0.9 * w, y + field - 0.08 * w], cm: 0.0 });
        }
        out.pieces.push(p);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { from: 60.0, to: 170.0, w: 120.0, t: 4.0, parts: 5, top: "round".into(), play: 0.15, screw: 4.0, tool: 0.0 }
    }
    #[test]
    fn every_chart_fits_together() {
        for top in TOPS {
            for (from, to, w, parts, tool) in [(60.0, 170.0, 120.0, 5, 0.0), (50.0, 200.0, 80.0, 6, 0.0), (70.0, 160.0, 200.0, 3, 6.0), (60.0, 170.0, 100.0, 1, 3.0), (0.0, 150.0, 120.0, 12, 0.0)] {
                let o = Opts { from, to, w, parts, tool, top: top.into(), ..defaults() };
                let g = growth(&o).unwrap();
                let name = format!("{top} {from} {w} {parts}");
                assert_eq!(g.pieces.len(), parts, "{name}");
                assert_eq!(clash(&g.pieces, o.t, 0.03), None, "{name}");
                for (i, p) in g.pieces.iter().enumerate() {
                    assert_eq!(p.area.len(), 1, "{name} {i}");
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 4.0, "{name} {i}: {th:?}");
                    assert!(p.lines.iter().flat_map(|l| &l.pts).all(|q| q[1].abs() < 1e-6 || inside(&p.area, q[0], q[1])), "{name} {i}");
                    let b = span(&p.area);
                    assert!(b[3] - b[1] <= g.long + 1e-6);
                }
                // Zahlen und Motive: ganz auf ihrem Stück, nichts übereinander
                let all: Vec<&Spot> = g.numbers.iter().chain(&g.motifs).chain(&g.name).collect();
                for (i, s) in all.iter().enumerate() {
                    let a = &g.pieces[s.piece].area;
                    let below = |y: f64| s.piece == 0 && y < 0.0;
                    assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| below(s.at[k[1]]) || inside(a, s.at[k[0]], s.at[k[1]])), "{name}: {s:?}");
                    assert!(all[..i].iter().all(|q| q.piece != s.piece || q.at[0] >= s.at[2] || s.at[0] >= q.at[2] || q.at[1] >= s.at[3] || s.at[1] >= q.at[3]), "{name}: {s:?}");
                }
                // im Feld für den Namen ist nirgends ein Schraubenloch
                let f = g.name.clone().unwrap();
                assert!((0..=40).all(|i| (0..=20).all(|j| inside(&g.pieces[f.piece].area, f.at[0] + (f.at[2] - f.at[0]) * i as f64 / 40.0, f.at[1] + (f.at[3] - f.at[1]) * j as f64 / 20.0))), "{name}");
                // jede Zehnerzahl einmal
                let mut cm: Vec<i64> = g.numbers.iter().map(|s| s.cm as i64).collect();
                cm.dedup();
                assert_eq!(cm.len() as f64, (to / 10.0).floor() - (from / 10.0 + 0.01).ceil() + 1.0, "{name}: {cm:?}");
            }
        }
    }
    /// von Hand: 1000 hoch, Trennstellen alle 100, Zapfen 20: vier Stücke gehen als 200 + 300 + 200 + 300 oder ähnlich auf,
    /// länger als 320 muss keins sein; mehr Stücke als Trennstellen gibt es nicht
    #[test]
    fn the_longest_piece_is_as_short_as_possible() {
        let at: Vec<f64> = (1..10).map(|k| k as f64 * 100.0).collect();
        let long = |s: &[f64]| s.iter().chain([&1000.0]).scan(0.0, |p, y| { let l = y - *p; *p = *y; Some((l, *y)) }).map(|(l, y)| if y < 1000.0 { l + 20.0 } else { l }).fold(0.0, f64::max);
        for (n, want) in [(0, 1000.0), (1, 520.0), (3, 320.0), (4, 220.0), (9, 120.0), (11, 120.0)] {
            let s = best_splits(&at, n, 1000.0, 20.0);
            assert_eq!((s.len(), long(&s)), (n.min(9), want), "{n}: {s:?}");
        }
        // ab Werk passt jedes Stück auf ein Bett mit 300 mm
        let g = growth(&Opts { from: 60.0, to: 160.0, w: 100.0, ..defaults() }).unwrap();
        assert!(g.pieces.len() == 5 && g.long < 300.0, "{}", g.long);
    }
    /// von Hand: Die Skala ist im fertigen Stück an jeder Stelle richtig, auch über die Fugen hinweg
    #[test]
    fn a_line_sits_at_its_height() {
        let g = growth(&defaults()).unwrap();
        for s in &g.numbers {
            let z = g.pieces[s.piece].at[0].o[2] + (s.at[1] + s.at[3]) / 2.0;
            assert!((z / 10.0 + 60.0 - s.cm).abs() < 1e-9, "{s:?}");
        }
        // Spiel in der Fuge: gerade Strecke und Kopf liegen 0,15 auseinander
        let (a, b) = (knob(50.0, 0.0, 10.0, 100.0, 0.0), knob(50.0, 0.0, 10.0, 100.0, 0.15));
        assert!((b[0][1] - a[0][1] - 0.15).abs() < 1e-9);
        let top = |v: &[XY]| v.iter().fold(0.0, |m: f64, q| m.max(q[1]));
        assert!((top(&a) - knob_high(10.0)).abs() < 0.05 && (top(&b) - top(&a) - 0.15).abs() < 0.02, "{} {}", top(&a), top(&b));
        // der Hals ist schmaler als der Kopf, sonst hielte nichts
        let half = |y0: f64, y1: f64| a.iter().filter(|q| q[1] > y0 && q[1] < y1 && q[0] > 50.0).fold(f64::MAX, |m, q| m.min(q[0] - 50.0));
        assert!(half(4.0, 6.0) < 7.5, "{}", half(4.0, 6.0));
    }
}
