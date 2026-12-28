//! MEDAILLENHALTER: ein Brett mit Stangen auf Trägern (die unteren stehen weiter vor, so hängt keine Reihe vor der anderen) oder eine
//! Platte aus einem Stück mit Schienen, die Abstandhalter von der Wand weghalten. Mit Ablage: über dem Brett mit den Stangen liegt noch
//! ein Bord für Pokale.
use crate::flatkit::{area_of, circle, cut, filleted, rect, round_rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["bars", "plate", "shelf"];
/// obere Kante der Platte
pub const TOPS: [&str; 3] = ["round", "arch", "ticket"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub top: String,
    pub w: f64,
    /// Höhe des Schriftfelds, Zahl und Abstand der Reihen, Höhe einer Stange oder Schiene
    pub head: f64,
    pub rows: usize,
    pub pitch: f64,
    pub bar: f64,
    /// Abstand der obersten Reihe von der Wand, jede weitere steht um `step` weiter vor
    pub reach: f64,
    pub step: f64,
    /// Tiefe der Ablage für Pokale (shelf)
    pub ledge: f64,
    /// Breite eines Bandes
    pub ribbon: f64,
    pub screw: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub pieces: Vec<Piece>,
    /// Feld für Text und Motiv auf dem ersten Teil
    pub text: [f64; 4],
    pub size: [f64; 3],
    /// so viele Bänder passen nebeneinander in eine Reihe
    pub each: usize,
    /// längstes freies Stück einer Stange
    pub free: f64,
    /// Lagen je Abstandhalter
    pub spacers: usize,
}

pub fn rack(o: &Opts) -> Result<Rack, String> {
    if o.kind == "plate" { one_plate(o) } else { bars(o) }
}
/// alle 350 mm ein Träger
fn posts(w: f64) -> usize {
    (w / 350.0 - 1e-9).ceil().max(1.0) as usize + 1
}
fn screw_hole(o: &Opts, c: XY) -> Multi {
    area_of(circle(c, (o.screw / 2.0).max(o.tool / 2.0)))
}
/// Höhe des Bogens über den Ecken
fn rise(o: &Opts) -> f64 {
    if o.top == "arch" { (0.12 * o.w).min(0.45 * o.head) } else { 0.0 }
}
/// Schriftfeld ab `low`, `side` vom Rand weg; unter einem Bogen schmaler, damit die Ecken auf dem Brett bleiben
fn words(o: &Opts, side: f64, low: f64, h: f64, margin: f64) -> [f64; 4] {
    let x = if o.top == "arch" { side.max(0.14 * o.w) } else { side };
    [x, low, o.w - x, h - 0.55 * rise(o) - margin]
}
/// Umriss des Bretts von (0, 0) bis (w, h)
fn outline(o: &Opts, h: f64) -> Result<Multi, String> {
    let w = o.w;
    Ok(match o.top.as_str() {
        "arch" => {
            // flacher Bogen über die ganze Breite
            let s = rise(o);
            let r = (w * w / 4.0 + s * s) / (2.0 * s);
            let a = (w / 2.0 / r).asin();
            let mut p = vec![[0.0, 0.0], [w, 0.0]];
            p.extend((0..=96).map(|i| a - 2.0 * a * i as f64 / 96.0).map(|k| [w / 2.0 + r * k.sin(), h - r + r * k.cos()]));
            area_of(soften(&p, 5.0, 0.0))
        }
        "ticket" => {
            let r = 10.0f64.min(0.2 * o.head).max(4.0);
            let corner = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|c| area_of(circle(c, r)));
            cut(rect(0.0, 0.0, w, h), &corner)?
        }
        _ => area_of(round_rect(0.0, 0.0, w, h, 8.0)),
    })
}

fn bars(o: &Opts) -> Result<Rack, String> {
    let (w, t, tool) = (o.w, o.t, o.tool);
    let n = o.rows.max(1);
    let m = (2.0 * t).max(8.0);
    // Höhe der Mitte jeder Stange über der Unterkante des Bretts
    let low = 14.0 + m + o.bar / 2.0;
    let z = |i: usize| low + (n - 1 - i) as f64 * o.pitch;
    let y = |i: usize| o.reach + i as f64 * o.step;
    // Träger an der Wand von `foot` bis `top`
    let (foot, top) = (14.0, z(0) + o.bar / 2.0 + m);
    let h = top + 6.0 + o.head;
    let k = posts(w);
    let e = 18.0 + t / 2.0;
    let xs: Vec<f64> = (0..k).map(|i| e + (w - 2.0 * e) * i as f64 / (k - 1) as f64).collect();
    let at: Vec<XY> = tabs(top - foot, 60.0, t).iter().map(|q| [q[0], q[1]]).collect();
    let bracket = {
        // y nach vorn, z nach oben ab `foot`
        let (hi, lo) = (o.bar / 2.0 + m, o.bar / 2.0 + m);
        let front = |i: usize| y(i) + t / 2.0 + m;
        let last = n - 1;
        let ring = vec![[0.0, 0.0], [front(last) * 0.55, 0.0], [front(last), z(last) - lo - foot + 4.0], [front(last), z(last) + hi - foot - 2.0], [front(0), top - foot], [0.0, top - foot]];
        // Ecken vorn rund, an der Wand eckig
        let ring = tidy(soften(&ring, 5.0, 0.0));
        let body = crate::flatkit::union(area_of(ring), &[rect(0.0, 0.0, 6.0, top - foot)])?;
        let q = tenons([0.0, top - foot], [0.0, 0.0], &at.iter().rev().map(|q| [top - foot - q[1], top - foot - q[0]]).collect::<Vec<_>>(), t);
        let slots: Vec<Multi> = (0..n).map(|i| mortises([y(i), z(i) - foot - o.bar / 2.0], true, &[[0.0, o.bar]], t, o.play, tool)).collect::<Vec<_>>().concat();
        plate(with_tenons(body, &q, tool)?, &slots)?
    };
    let mut holes: Vec<Multi> = xs.iter().flat_map(|x| mortises([*x, foot], true, &at, t, o.play, tool)).collect();
    // --- Ablage: steckt über dem Schriftfeld im Brett und liegt auf zwei Stützen an den Enden; das Brett schaut oben noch heraus
    let ledge = o.kind == "shelf";
    let cons = (0.62 * o.head).min(0.9 * o.ledge).max(6.0 * t).min(o.head - 4.0);
    let (up, out_to) = (tabs(cons - 1.5 * t, 60.0, t), tabs(0.8 * o.ledge - 1.5 * t, 70.0, t));
    let along = tabs(w - 2.0 * (e + t), 160.0, t).iter().map(|q| [q[0] + e + t, q[1] + e + t]).collect::<Vec<XY>>();
    if ledge {
        holes.extend([xs[0], xs[k - 1]].iter().flat_map(|x| mortises([*x, h - cons], true, &up, t, o.play, tool)));
        holes.extend(mortises([0.0, h + t / 2.0], false, &along, t, o.play, tool));
    }
    let mut out = Rack { size: [w, t + y(n - 1) + t / 2.0 + m, h], ..Default::default() };
    if o.screw > 0.0 {
        // oben neben dem Schriftfeld, unten zwischen den Trägern
        let a = o.screw + 7.0;
        let ys = if o.top == "arch" { h - rise(o) - 4.0 } else { h - a };
        holes.extend([[a, ys], [w - a, ys]].map(|c| screw_hole(o, c)));
        let mid = (k - 1).max(1);
        holes.extend((0..mid).map(|i| screw_hole(o, [(xs[i] + xs[i + 1]) / 2.0, foot + (top - foot) * 0.5])));
    }
    let mut side = if o.screw > 0.0 { 2.0 * o.screw + 12.0 } else { 10.0 };
    if ledge {
        side = side.max(e + t / 2.0 + 8.0);
    }
    out.text = words(o, side, top + 8.0, h, 7.0);
    let shape = if ledge { area_of(round_rect(0.0, 0.0, w, h + t + (2.5 * t).max(14.0), 8.0)) } else { outline(o, h)? };
    let board = plate(shape, &holes)?;
    // die Stange steckt durch alle Träger und schaut außen 8 mm heraus
    let (x0, x1) = (xs[0] - t / 2.0 - 8.0, xs[k - 1] + t / 2.0 + 8.0);
    let strip = area_of(round_rect(0.0, 0.0, x1 - x0, o.bar, 3.0f64.min(o.bar / 3.0)));
    out.free = (w - 2.0 * e) / (k - 1) as f64 - t;
    out.each = (k - 1) * (out.free / o.ribbon + 1e-9).floor() as usize;
    out.pieces = vec![
        Piece::new("medalBoard", board, vec![Place::front([0.0, t, 0.0])]),
        // von der Wand (y = 0) nach vorn: die Platte zeigt mit der Vorderseite nach −y
        Piece::new("medalArm", bracket, xs.iter().map(|x| Place { o: [x + t / 2.0, 0.0, foot], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect()),
        Piece::new("medalBar", strip, (0..n).map(|i| Place::front([x0, -y(i) + t / 2.0, z(i) - o.bar / 2.0])).collect()),
    ];
    if ledge {
        // Stütze: u von der Wand nach vorn, v nach oben; unten geschwungen
        let l = 0.8 * o.ledge;
        let lip = (2.0 * t).max(8.0);
        let mut ring: Vec<XY> = vec![[0.0, 0.0], [lip, 0.0]];
        ring.extend((0..=32).map(|i| std::f64::consts::FRAC_PI_2 * i as f64 / 32.0).map(|a| [lip + (l - lip) * (1.0 - a.cos()), (cons - lip) * a.sin()]));
        ring.extend([[l, cons], [0.0, cons]]);
        let mut q = tenons([0.0, cons], [0.0, 0.0], &up.iter().rev().map(|q| [cons - q[1], cons - q[0]]).collect::<Vec<_>>(), t);
        q.extend(tenons([l, cons], [0.0, cons], &out_to.iter().rev().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>(), t));
        let arm = with_tenons(area_of(tidy(ring)), &q, tool)?;
        let over = 10.0;
        let mut cuts = vec![];
        for x in [xs[0], xs[k - 1]] {
            cuts.extend(mortises([x, -l], true, &out_to.iter().rev().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>(), t, o.play, tool));
        }
        // vorn runde Ecken, hinten stößt es an das Brett
        let bord = filleted(&[([-over, -o.ledge], 8.0), ([w + over, -o.ledge], 8.0), ([w + over, 0.0], 0.0), ([-over, 0.0], 0.0)]);
        let back = tenons([w, 0.0], [0.0, 0.0], &along.iter().rev().map(|q| [w - q[1], w - q[0]]).collect::<Vec<_>>(), t);
        let bord = with_tenons(area_of(bord), &back, tool)?;
        out.pieces.push(Piece::new("medalLedge", plate(bord, &cuts)?, vec![Place::flat([0.0, 0.0, h])]));
        out.pieces.push(Piece::new("medalHold", arm, [xs[0], xs[k - 1]].iter().map(|x| Place { o: [x + t / 2.0, 0.0, h - cons], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect()));
        out.size = [w + 2.0 * over, out.size[1].max(o.ledge + t), h + t + (2.5 * t).max(14.0)];
    }
    Ok(out)
}

fn one_plate(o: &Opts) -> Result<Rack, String> {
    let (w, t) = (o.w, o.t);
    let n = o.rows.max(1);
    // Rand links und rechts, Platz über einer Schiene
    let side = (o.screw * 2.0 + 10.0).max(16.0);
    let gap = o.pitch - o.bar;
    let r = 4.0f64.min(gap / 3.0).max(o.tool / 2.0);
    if gap < 6.0 {
        return Err("gap".into());
    }
    let h = o.head + n as f64 * o.pitch;
    let k = posts(w - 2.0 * side) - 1;
    let post = o.bar.max(10.0);
    let field = (w - 2.0 * side - (k - 1) as f64 * post) / k as f64;
    let mut holes: Vec<Multi> = vec![];
    for i in 0..n {
        let y = i as f64 * o.pitch + o.bar;
        for j in 0..k {
            let x = side + j as f64 * (field + post);
            holes.push(area_of(round_rect(x, y, x + field, y + gap, r)));
        }
    }
    let mut out = Rack { size: [w, t, h], free: field, each: k * (field / o.ribbon + 1e-9).floor() as usize, ..Default::default() };
    let mut spots: Vec<XY> = vec![];
    if o.screw > 0.0 {
        let a = side / 2.0;
        let up = if o.top == "arch" { h - rise(o) - 4.0 } else if o.top == "ticket" { h - a - 8.0 } else { h - a };
        let down = if o.top == "ticket" { a + 8.0 } else { a };
        spots = vec![[a, down], [w - a, down], [w - a, up], [a, up]];
        holes.extend(spots.iter().map(|c| screw_hole(o, *c)));
    }
    let board = plate(outline(o, h)?, &holes)?;
    // Bänder brauchen Platz hinter der Schiene
    out.spacers = if o.screw > 0.0 { (o.reach / t - 0.05).ceil().max(1.0) as usize } else { 0 };
    let off = out.spacers as f64 * t;
    out.size[1] = t + off;
    out.pieces.push(Piece::new("medalPlate", board, vec![Place::front([0.0, 0.0, 0.0])]));
    if out.spacers > 0 {
        let ring = cut(area_of(circle([0.0, 0.0], side / 2.0 - 1.0)), &[screw_hole(o, [0.0, 0.0])])?;
        let at = spots.iter().flat_map(|c| (0..out.spacers).map(move |i| Place::front([c[0], (i + 1) as f64 * t, c[1]]))).collect();
        out.pieces.push(Piece::new("medalSpacer", ring, at));
    }
    out.text = words(o, if o.screw > 0.0 { side + 4.0 } else { 10.0 }, n as f64 * o.pitch + 8.0, h, 9.0);
    Ok(out)
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), top: "round".into(), w: 400.0, head: 90.0, rows: 2, pitch: 50.0, bar: 14.0, reach: 26.0, step: 22.0, ledge: 90.0, ribbon: 25.0, screw: 4.0, t: 6.0, play: 0.15, tool: 0.0 };
    if kind == "plate" { Opts { pitch: 34.0, bar: 10.0, reach: 12.0, t: 4.0, ..o } } else { o }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    #[test]
    fn every_rack_goes_together() {
        for kind in KINDS {
            for top in TOPS {
                for (w, rows, t, tool, screw) in [(400.0, 2, 6.0, 0.0, 4.0), (250.0, 1, 4.0, 0.0, 0.0), (900.0, 4, 9.0, 4.0, 5.0)] {
                    let o = Opts { top: top.into(), w, rows, t, tool, screw, ..defaults(kind) };
                    let s = rack(&o).unwrap();
                    let name = format!("{kind} {top} {w}");
                    assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                        assert!(th.0 > 3.0, "{name} {}: {th:?}", p.name);
                    }
                    let q = s.text;
                    assert!(q[2] - q[0] > 0.7 * w && q[3] - q[1] > 0.5 * o.head, "{name}: {q:?}");
                    // das Schriftfeld liegt ganz auf dem Brett
                    for x in 0..=20 {
                        for y in [q[1], q[3]] {
                            assert!(inside(&s.pieces[0].area, q[0] + (q[2] - q[0]) * x as f64 / 20.0, y), "{name}: {x} {y}");
                        }
                    }
                }
            }
        }
    }
    /// von Hand: äußere Träger mit der Mitte 21 vom Rand, einer in der Mitte: (400 − 42) / 2 − 6 = 173 frei, das sind zweimal
    /// 6 Bänder zu 25; bei 350 reichen zwei Träger: 350 − 42 − 6 = 302
    #[test]
    fn a_board_by_hand() {
        let s = rack(&defaults("bars")).unwrap();
        assert_eq!((s.free, s.each, s.pieces[1].at.len(), s.pieces[2].at.len()), (173.0, 12, 3, 2));
        let s = rack(&Opts { w: 350.0, ..defaults("bars") }).unwrap();
        assert_eq!((s.free, s.each, s.pieces[1].at.len()), (302.0, 12, 2));
        // die untere Reihe steht 22 weiter vor und hängt 50 tiefer
        let b = &s.pieces[2].at;
        assert_eq!((b[0].o[1] - b[1].o[1], b[0].o[2] - b[1].o[2]), (22.0, 50.0));
    }
    /// aus einem Stück: Rand 18, 364 frei auf zwei Felder mit 10 dazwischen, also 177 und 7 Bänder je Feld; 12 mm sind drei Lagen zu 4
    #[test]
    fn a_plate_by_hand() {
        let s = rack(&defaults("plate")).unwrap();
        assert_eq!((s.free, s.each, s.spacers), (177.0, 14, 3));
        assert_eq!((s.size, s.pieces[1].at.len()), ([400.0, 16.0, 158.0], 12));
        assert!(rack(&Opts { pitch: 12.0, ..defaults("plate") }).is_err());
    }
}
