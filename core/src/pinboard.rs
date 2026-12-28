//! KUGELBRETT: ein schräges Brett zwischen zwei Wangen, darauf Rundhölzer im Dreieck versetzt und unten Fächer. Die Murmel rollt oben
//! los und fällt von Stift zu Stift. Welt: vorn (unten am Hang) ist y = 0, das Brett steigt nach hinten an.
use crate::flatkit::{area_of, circle, filleted, rect, slot, soften, turned, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub ball: f64,
    /// Durchmesser der Stifte
    pub rod: f64,
    /// Zahl der Fächer nebeneinander und der Reihen aus Stiften
    pub cols: usize,
    pub rows: usize,
    pub slope: f64,
    /// Länge der Fächer
    pub tray: f64,
    /// so hoch steht das Schild oben über, 0 = ohne
    pub head: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub pieces: Vec<Piece>,
    pub size: [f64; 3],
    /// Stifte: Lage und Länge; sie stecken im Brett und schließen unten bündig ab
    pub pins: Vec<Place>,
    pub long: f64,
    /// Feld für einen Namen auf dem Schild, Felder für die Punkte in den Fächern: Teil und Rechteck
    pub text: Option<(usize, [f64; 4])>,
    pub bins: Vec<[f64; 4]>,
}
/// Abstand der Stifte: Zwischen zweien kommt die Murmel mit Luft durch, und in jedes Fach passt sie hinein
pub fn pitch(o: &Opts) -> f64 {
    1.15 * o.ball + o.rod.max(o.t) + 2.0
}
/// Spiel der Stifte im Loch: Sie werden eingeleimt
pub const FIT: f64 = 0.1;

pub fn board(o: &Opts) -> Result<Board, String> {
    let (t, d, tool) = (o.t, o.ball, o.tool);
    let (s, c) = o.slope.to_radians().sin_cos();
    let p = pitch(o);
    let (cols, rows) = (o.cols.clamp(3, 15), o.rows.clamp(2, 24));
    let w = cols as f64 * p;
    let q = p * 0.75f64.sqrt();
    // vom unteren Rand: Fächer, dann Luft für eine Murmel, Stifte, oben Platz zum Loslassen
    let first = o.tray + 0.5 * p + d;
    let l = first + (rows - 1) as f64 * q + o.rod / 2.0 + 2.2 * d;
    // Wände so hoch über dem Brett, dass die Murmel nicht darüber springt
    let wall = (1.25 * d).max(3.0 * t);
    if o.tray < 1.5 * d || o.rod < 2.5 {
        return Err("small".into());
    }
    // Brett: x quer, y den Hang hinauf. Unterseite geht durch (y = 0, z = lift)
    let lift = (2.0 * t).max(10.0);
    let deck = Place { o: [t, s * t, lift], u: [1.0, 0.0, 0.0], v: [0.0, c, s] };
    // Abstand zu den Leisten unten und oben, sonst wird das Holz der Wange dazwischen zu dünn
    let side_tabs: Vec<XY> = tabs(l - 4.0 * t, 90.0, t).iter().map(|q| [q[0] + 2.0 * t, q[1] + 2.0 * t]).collect();
    let mut body = tenons([w, 0.0], [w, l], &side_tabs, t);
    body.extend(tenons([0.0, l], [0.0, 0.0], &side_tabs.iter().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>(), t));
    let mut holes: Vec<Multi> = vec![];
    let mut pins = vec![];
    for i in 0..rows {
        let y = first + i as f64 * q;
        // jede zweite Reihe um eine halbe Teilung versetzt; am Rand fehlt der Stift, sonst klemmt die Murmel zwischen ihm und der Wand
        let at: Vec<f64> = if i % 2 == 0 { (1..cols).map(|k| k as f64 * p).collect() } else { (1..cols - 1).map(|k| (k as f64 + 0.5) * p).collect() };
        for x in at {
            holes.push(area_of(circle([x, y], (o.rod + FIT) / 2.0)));
            pins.push(deck.plus(deck_at(&deck, x, y)));
        }
    }
    // Wände der Fächer unter den Stiften der ersten Reihe
    let bin_tabs = tabs(o.tray, 60.0, t);
    let gate = |x: f64| mortises([x, 0.0], true, &bin_tabs, t, o.play, tool);
    for k in 1..cols {
        holes.extend(gate(k as f64 * p));
    }
    let deck_area = plate(with_tenons(rect(0.0, 0.0, w, l), &body, tool)?, &holes)?;
    let (high, low) = (wall.min(1.1 * d), 0.0);
    let fin = with_tenons(rect(0.0, low, o.tray, high), &tenons([0.0, 0.0], [o.tray, 0.0], &bin_tabs, t), tool)?;
    // Fach: senkrecht auf dem Brett, der Hang ist u
    let n = deck.n();
    let top_of = |x: f64, y: f64| deck.at(x, y, t);
    let fins: Vec<Place> = (1..cols).map(|k| Place { o: top_of(k as f64 * p + t / 2.0, 0.0), u: deck.v, v: n }).map(|q| flip(q, t)).collect();
    // Leisten unten und oben quer dazwischen, senkrecht auf dem Brett: unten eine Wand, oben ein Schild
    let head = if o.head < 8.0 { 0.0 } else { o.head };
    let strip = |h: f64, up: f64| -> Result<(Multi, Vec<XY>), String> {
        let at = tabs(h, 60.0, t);
        let mut e = tenons([w, 0.0], [w, h], &at, t);
        e.extend(tenons([0.0, h], [0.0, 0.0], &at.iter().map(|q| [h - q[1], h - q[0]]).collect::<Vec<_>>(), t));
        // nur oben rund
        let r = (0.4 * up).min(14.0);
        let ring = if up > 0.0 { filleted(&[([0.0, 0.0], 0.0), ([w, 0.0], 0.0), ([w, h + up], r), ([0.0, h + up], r)]) } else { vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]] };
        Ok((with_tenons(area_of(ring), &e, tool)?, at))
    };
    let tall = t + wall;
    let (stop, stop_at) = strip(tall, 0.0)?;
    let (sign, sign_at) = strip(tall, head)?;
    // vorn liegt die Leiste vor dem Brett, oben dahinter
    let stop_place = Place { o: deck.at(0.0, 0.0, 0.0), u: deck.u, v: n };
    let sign_place = Place { o: deck.at(0.0, l + t, 0.0), u: deck.u, v: n };
    // Wange: Umriss in y und z, Unterkante waagerecht. a = Weg am Hang, b = Höhe über der Unterseite des Bretts
    let yz = |a: f64, b: f64| -> XY { let q = deck.at(0.0, a, b); [q[1], q[2]] };
    let edge = (1.2 * t).max(6.0);
    let (a0, a1) = (-t - edge, l + t + edge);
    let (f, mut b) = (yz(a0, tall), yz(a1, tall));
    // hinten steht die Wange senkrecht, auch hinter der unteren Ecke des Schilds
    let back = yz(a1, 0.0)[0];
    b = [back, b[1] + (back - b[0]) * s / c];
    let ring = [[f[0], 0.0], [b[0], 0.0], b, f];
    let hole = |a: f64, b: f64, x: f64, y: f64| {
        let g = o.play / 2.0;
        area_of(turned(slot(a - g, b - g, x + g, y + g, tool, [true; 4]), o.slope.to_radians(), yz(0.0, 0.0)))
    };
    let mut cuts: Vec<Multi> = side_tabs.iter().map(|q| hole(q[0], 0.0, q[1], t)).collect();
    cuts.extend(stop_at.iter().map(|q| hole(-t, q[0], 0.0, q[1])));
    cuts.extend(sign_at.iter().map(|q| hole(l, q[0], l + t, q[1])));
    let cheek = plate(area_of(soften(&ring, 6.0, 0.0)), &cuts)?;
    let pieces = vec![
        Piece::new("pinBoard", deck_area, vec![deck]),
        Piece::new("pinCheek", cheek, vec![Place::side([0.0; 3]), Place::side([w + t, 0.0, 0.0])]),
        Piece::new("pinSign", sign, vec![sign_place]),
        Piece::new("marbleStop", stop, vec![stop_place]),
        Piece::new("pinFin", fin, fins),
    ];
    let m = 4.0;
    let bins = (0..cols).map(|k| [k as f64 * p + t / 2.0 + 3.0, m, (k + 1) as f64 * p - t / 2.0 - 3.0, (o.tray - m).min(p + m)]).collect();
    let up = sign_place.at(0.0, tall + head, 0.0)[2].max(b[1]);
    Ok(Board {
        pieces,
        size: [w + 2.0 * t, b[0] - f[0], up],
        pins,
        long: t + 1.1 * d,
        text: (head > 0.0).then(|| (2, [0.12 * w, tall + 0.1 * head, 0.88 * w, tall + 0.85 * head])),
        bins,
    })
}
fn deck_at(p: &Place, x: f64, y: f64) -> [f64; 3] {
    std::array::from_fn(|i| p.u[i] * x + p.v[i] * y)
}
/// dieselbe Fläche, aber die Dicke geht zur anderen Seite, wenn die Normale in −x zeigt
fn flip(p: Place, t: f64) -> Place {
    if p.n()[0] > 0.0 { p.plus([-t, 0.0, 0.0]) } else { p }
}

#[cfg(test)]
pub(crate) fn defaults() -> Opts {
    Opts { ball: 16.0, rod: 6.0, cols: 7, rows: 8, slope: 14.0, tray: 60.0, head: 40.0, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn cases() -> Vec<Opts> {
        let list = [(16.0, 6.0, 7, 8, 14.0, 60.0, 40.0, 4.0, 0.0), (12.0, 4.0, 3, 2, 6.0, 20.0, 0.0, 3.0, 0.0), (25.0, 8.0, 5, 9, 30.0, 80.0, 90.0, 9.0, 3.0), (14.0, 10.0, 11, 14, 20.0, 50.0, 20.0, 3.0, 0.0)];
        list.map(|(ball, rod, cols, rows, slope, tray, head, t, tool)| Opts { ball, rod, cols, rows, slope, tray, head, t, tool, ..defaults() }).to_vec()
    }
    #[test]
    fn every_pin_board_goes_together() {
        for o in cases() {
            let b = board(&o).unwrap();
            let name = format!("{} {} {}", o.ball, o.cols, o.t);
            assert_eq!(clash(&b.pieces, o.t, 0.03), None, "{name}");
            for p in &b.pieces {
                assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 2.9, "{name} {}: {th:?}", p.name);
            }
            // nichts ragt unter den Tisch
            for p in &b.pieces {
                for a in &p.at {
                    for q in p.area.iter().flatten().flatten() {
                        assert!([0.0, o.t].iter().all(|s| a.at(q[0], q[1], *s)[2] > -1e-6), "{name} {}", p.name);
                    }
                }
            }
            if let Some((i, q)) = b.text {
                assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&b.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
            }
            assert_eq!(b.bins.len(), o.cols);
            assert!(b.bins.iter().all(|q| q[2] - q[0] > 6.0 && [[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&b.pieces[0].area, q[k[0]], q[k[1]]))), "{name}");
            // die Stifte stehen in ihren Löchern
            for p in &b.pins {
                let q = b.pieces[0].at[0].back(p.o);
                assert!(q[2].abs() < 1e-9 && !inside(&b.pieces[0].area, q[0], q[1]) && inside(&b.pieces[0].area, q[0] + o.rod / 2.0 + 0.3, q[1]), "{name}: {q:?}");
            }
        }
        assert_eq!(board(&Opts { tray: 10.0, ..defaults() }).unwrap_err(), "small");
    }
    /// die Murmel kommt von jeder Stelle in ein Fach, ohne je bergauf zu rollen: Nirgends bleibt sie zwischen Stift und Wand liegen
    #[test]
    fn the_marble_never_gets_stuck() {
        for o in cases() {
            let b = board(&o).unwrap();
            let name = format!("{} {} {}", o.ball, o.cols, o.t);
            let s = span(&b.pieces[0].area);
            let (w, l) = (o.cols as f64 * pitch(&o), s[3]);
            let pins: Vec<XY> = b.pins.iter().map(|p| b.pieces[0].at[0].back(p.o)).map(|q| [q[0], q[1]]).collect();
            let r = o.ball / 2.0;
            let k = 2.0;
            let (nx, ny) = ((w * k) as usize + 1, (l * k) as usize);
            let free = |x: f64, y: f64| {
                x > r && x < w - r && y > r && pins.iter().all(|p| (p[0] - x).hypot(p[1] - y) > r + o.rod / 2.0) && (y > o.tray + r || (1..o.cols).all(|i| {
                    let e = (x - i as f64 * pitch(&o)).abs() - o.t / 2.0;
                    if y <= o.tray { e > r } else { e.max(0.0).hypot(y - o.tray) > r }
                }))
            };
            let ok: Vec<bool> = (0..nx * ny).map(|i| free((i % nx) as f64 / k, (i / nx) as f64 / k)).collect();
            // von unten nach oben: Welche Stellen führen abwärts in ein Fach?
            let mut good = vec![false; nx * ny];
            for y in 0..ny {
                for x in 0..nx {
                    let i = y * nx + x;
                    good[i] = ok[i] && ((y as f64) < o.tray / 2.0 * k || (y > 0 && (x.max(1) - 1..=(x + 1).min(nx - 1)).any(|a| good[i - nx - x + a])));
                }
                // waagerecht rollt sie weiter
                for x in (1..nx).chain((0..nx - 1).rev().map(|x| x + nx)) {
                    let (i, j) = if x < nx { (y * nx + x, y * nx + x - 1) } else { (y * nx + x - nx, y * nx + x - nx + 1) };
                    good[i] |= ok[i] && good[j];
                }
            }
            let bad = (0..nx * ny).filter(|i| ok[*i] && !good[*i]).count();
            assert_eq!(bad, 0, "{name}");
            // und in jedes Fach passt eine
            for i in 0..o.cols {
                assert!(free((i as f64 + 0.5) * pitch(&o), o.tray / 2.0), "{name} {i}");
            }
        }
    }
    /// von Hand: 1,15 · 16 + 6 + 2 = 26,4 je Fach, 7 Fächer sind 184,8; Reihen im Wechsel 6 und 5 Stifte
    #[test]
    fn a_board_by_hand() {
        let b = board(&defaults()).unwrap();
        assert!((pitch(&defaults()) - 26.4).abs() < 1e-9);
        assert!((b.size[0] - 192.8).abs() < 1e-9, "{:?}", b.size);
        assert_eq!(b.pins.len(), 4 * 6 + 4 * 5);
        assert!((b.long - 21.6).abs() < 1e-9);
    }
}
