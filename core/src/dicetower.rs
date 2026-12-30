//! WÜRFELTURM: Würfel fallen oben hinein, rollen über schräge Bretter abwechselnd nach vorn und hinten und kommen unten in einer Ablage
//! heraus. Überall ist mehr Platz als die Raumdiagonale eines Würfels, so kann einer allein nicht stecken bleiben.
//! Vorn ist y = 0 (die Ablage), unten z = 0, links x = 0. Jede Platte zeigt mit der Oberseite nach außen.
use crate::flatkit::{area_of, mirrored, rect, slot, soften, span, turned, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;

pub const TOPS: [&str; 9] = ["castle", "house", "arch", "flat", "gothic", "wave", "steps", "cat", "bear"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    /// Rand oben
    pub top: String,
    /// Kante des größten Würfels
    pub dice: f64,
    /// Breite und Tiefe im Turm
    pub w: f64,
    pub deep: f64,
    /// Zahl der schrägen Bretter und ihre Neigung in Grad
    pub n: usize,
    pub slope: f64,
    /// Länge der Ablage und Höhe ihres Rands
    pub tray: f64,
    pub rim: f64,
    /// Steine der Mauer gravieren
    pub bricks: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Tower {
    pub pieces: Vec<Piece>,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    /// Feld für Text oder Motive auf der Vorderseite
    pub text: Option<(usize, [f64; 4])>,
}

/// freier Weg überall im Turm: etwas mehr als die Raumdiagonale (√3 = 1,73)
pub fn clear(dice: f64) -> f64 {
    1.8 * dice
}
/// so tief muss der Turm sein, damit kein Würfel gerade durchfällt
pub fn least_deep(o: &Opts) -> f64 {
    2.0 * clear(o.dice) + 2.0
}
pub fn least_wide(o: &Opts) -> f64 {
    clear(o.dice) + 4.0
}
/// Zinnen: ungerade viele Felder, die äußeren stehen; liefert die Stücke von x0 bis x1 über der Höhe z
fn merlons(x0: f64, x1: f64, z: f64, h: f64) -> Vec<Multi> {
    let n = (((x1 - x0) / (1.1 * h)).round() as usize).max(3) | 1;
    let f = (x1 - x0) / n as f64;
    (0..n).step_by(2).map(|i| rect(x0 + i as f64 * f, z - 1.0, x0 + (i + 1) as f64 * f, z + h)).collect()
}
/// Mauersteine als Rechtecke aus Ritzlinien: Reihen im Verband, nur etwa jeder dritte, nie über den Rand, ein Loch oder das Feld `keep`
pub fn stones(area: &Multi, high: f64, margin: f64, keep: Option<[f64; 4]>) -> Vec<ScoreLine> {
    let b = span(area);
    let (h, w) = (high, 2.1 * high);
    let g = high * 0.22;
    let rings: Vec<&Vec<XY>> = area.iter().flatten().collect();
    let mut out = vec![];
    let (nx, ny) = (((b[2] - b[0]) / (w + g)).ceil() as i64 + 1, ((b[3] - b[1]) / (h + g)).ceil() as i64);
    for j in 0..ny {
        for i in -1..nx {
            // gleichmäßig gestreut und immer gleich
            if (i * 7 + j * 5 + (i * j) % 4).rem_euclid(11) >= 5 {
                continue;
            }
            let x = b[0] + margin + i as f64 * (w + g) + if j % 2 == 1 { (w + g) / 2.0 } else { 0.0 };
            let y = b[1] + margin + j as f64 * (h + g);
            let q = [x, y, x + w, y + h];
            if keep.is_some_and(|k| q[0] < k[2] + margin && q[2] > k[0] - margin && q[1] < k[3] + margin && q[3] > k[1] - margin) {
                continue;
            }
            // Punkte rundherum: überall im Holz und `margin` vom Rand weg
            let around = (0..=6).flat_map(|k| { let s = k as f64 / 6.0; [[x + w * s, y], [x + w * s, y + h], [x, y + h * s], [x + w, y + h * s]] });
            // nur im Umriss, in keinem Loch
            let free = |p: XY| { let d: Vec<f64> = rings.iter().map(|r| crate::motifs::gap(&r[..r.len() - 1], p)).collect(); d.iter().all(|d| d.abs() >= margin) && d.iter().filter(|d| **d > 0.0).count() == 1 };
            if around.into_iter().all(free) {
                out.push(ScoreLine { closed: true, pts: crate::flatkit::closed(crate::flatkit::round_rect(x, y, x + w, y + h, 0.12 * high)) });
            }
        }
    }
    out
}

pub fn tower(o: &Opts) -> Result<Tower, String> {
    let (t, tool, p) = (o.t, o.tool, o.play / 2.0);
    let (deep, w) = (o.deep, o.w);
    if deep < least_deep(o) - 1e-6 || w < least_wide(o) - 1e-6 {
        return Err("narrow".into());
    }
    let a = o.slope.clamp(15.0, 60.0).to_radians();
    let (s, c, tan) = (a.sin(), a.cos(), a.tan());
    let free = clear(o.dice);
    // Holz neben den Schlitzen
    let m = (1.2 * t).max(6.0);
    // Oberseite des Bodens; Vorderseite des Turms, innen vorn und innen hinten
    let floor = m + t;
    let face = m + t + o.tray;
    let (y0, y1) = (face + t, face + t + deep);
    let depth = y1 + t + m;

    // --- schräge Bretter. Das unterste führt nach vorn hinaus, sein vorderes Ende steht auf dem Boden
    let foot = face + t * s;
    let mut rows = vec![(true, (y1 - foot) / c, [foot, floor])];
    let mouth = floor + t * c + t * tan + free / c;
    // Oberseite, verlängert bis zur Wand, an der das Brett hängt
    let mut high = floor + t * c + (y1 - face) * tan;
    for i in 1..o.n.max(1) {
        let back = i % 2 == 0;
        high += free / c + t * c + (deep - free) * tan - (free + t * s) * tan;
        let long = (deep - free - t * s) / c;
        // Unterkante am hohen Ende
        let up = high - t * s * tan - t * c;
        rows.push((back, long, if back { [y1 - long * c, up - long * s] } else { [y0, up] }));
    }
    let h = high + (1.4 * o.dice).max(18.0);
    let mut cuts: Vec<Multi> = vec![];
    let mut pieces: Vec<Piece> = vec![];
    let board = |long: f64, tall: f64, body: Multi, at: &[XY]| -> Result<Multi, String> {
        // Zapfen links und rechts an einer Platte `long` × `tall`
        let mut tn = tenons([long, 0.0], [long, tall], at, t);
        tn.extend(tenons([0.0, tall], [0.0, 0.0], &at.iter().map(|q| [tall - q[1], tall - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(body, &tn, tool)
    };
    let mut ramps: Vec<Piece> = vec![];
    for (back, long, at) in &rows {
        let k = tabs(*long, 60.0, t);
        let turn = if *back { a } else { -a };
        cuts.extend(k.iter().map(|q| area_of(turned(slot(q[0] - p, -p, q[1] + p, t + p, tool, [true; 4]), turn, *at))));
        ramps.push(Piece::new("diceRamp", board(w, *long, rect(0.0, 0.0, w, *long), &k)?, vec![Place { o: [t, at[0], at[1]], u: [1.0, 0.0, 0.0], v: [0.0, c, turn.sin()] }]));
    }
    // --- Boden, Rand der Ablage
    let k = tabs(depth - 2.0 * m, 80.0, t);
    cuts.extend(mortises([m, m + t / 2.0], false, &k, t, o.play, tool));
    let base = Piece::new("diceBase", board(w, depth - 2.0 * m, rect(0.0, 0.0, w, depth - 2.0 * m), &k)?, vec![Place::flat([t, m, m])]);
    let k = tabs(o.rim, 60.0, t);
    cuts.extend(mortises([m + t / 2.0, floor], true, &k, t, o.play, tool));
    let lip = Piece::new("diceLip", board(w, o.rim, rect(0.0, 0.0, w, o.rim), &k)?, vec![Place::front([t, m + t, floor])]);
    // --- Vorder- und Rückwand; der Aufsatz ragt über die Seiten hinaus
    let crown = 0.16 * w;
    let head = |z: f64| -> Vec<Multi> {
        match o.top.as_str() {
            "castle" => merlons(0.0, w, z, crown),
            "house" => vec![area_of(vec![[0.0, z - 1.0], [w, z - 1.0], [w, z], [w / 2.0, z + 0.45 * w], [0.0, z]])],
            "arch" => vec![area_of([[0.0, z - 1.0], [w, z - 1.0]].into_iter().chain((0..=48).map(|i| std::f64::consts::PI * i as f64 / 48.0).map(|q| [w / 2.0 + w / 2.0 * q.cos(), z + 0.3 * w * q.sin()])).collect())],
            id => crate::motifs::ridge(id, w, crate::motifs::ridge_high(id) * w).map_or(vec![], |e| vec![area_of([[0.0, z - 1.0], [w, z - 1.0]].into_iter().chain(e.into_iter().map(|q| [q[0] + w / 2.0, z + q[1]])).collect())]),
        }
    };
    let mut wall = |tall: f64, y: f64, z: f64| -> Result<Multi, String> {
        let k = tabs(tall, 80.0, t);
        cuts.extend(mortises([y, z], true, &k, t, o.play, tool));
        board(w, tall, union(rect(0.0, 0.0, w, tall), &head(tall))?, &k)
    };
    let front = Piece::new("diceFront", wall(h - mouth, face + t / 2.0, mouth)?, vec![Place::front([t, y0, mouth])]);
    let rear = Piece::new("diceBack", wall(h - floor, y1 + t / 2.0, floor)?, vec![Place { o: [t + w, y1, floor], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }]);
    // --- Seiten: hinten der Turm, vorn die niedrige Ablage
    let low = floor + o.rim + 0.25 * m;
    let ring = soften(&[[0.0, 0.0], [depth, 0.0], [depth, h], [face - m, h], [face - m, low], [0.0, low]], (0.4 * m).min(3.0), (0.5 * o.rim).max(tool / 2.0 + 0.1));
    let mut body = area_of(ring);
    if o.top == "castle" {
        body = union(body, &merlons(face - m, depth, h, crown).into_iter().map(|q| { let b = span(&q); rect(b[0], b[1] - 4.0, b[2], b[3]) }).collect::<Vec<_>>())?;
    }
    let right = plate(body, &cuts)?;
    let left = mirrored(&right, depth);
    // Feld für den Text: über der Öffnung, unter dem Rand
    let (fw, fh) = (w, h - mouth);
    let mid = 0.52 * fh;
    let half = (0.18 * fh).clamp(4.0, 30.0);
    let field = [0.09 * fw, mid - half, 0.91 * fw, mid + half];
    let text = (fh > 24.0).then_some((0, field));
    pieces.push(front);
    pieces.push(rear);
    pieces.push(Piece::new("diceSide", right, vec![Place::side([t + w, 0.0, 0.0])]));
    pieces.push(Piece::new("diceSide", left, vec![Place { o: [t, depth, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }]));
    if o.bricks {
        let size = (0.11 * w).clamp(5.0, 12.0);
        for (i, q) in pieces.iter_mut().enumerate() {
            q.lines = stones(&q.area, size, 1.5, text.filter(|x| x.0 == i).map(|x| x.1));
        }
    }
    pieces.extend(ramps);
    pieces.push(base);
    pieces.push(lip);
    let top = match o.top.as_str() {
        "castle" => crown,
        "house" => 0.45 * w,
        "arch" => 0.3 * w,
        "flat" => 0.0,
        id => crate::motifs::ridge_high(id) * w,
    };
    Ok(Tower { pieces, size: [w + 2.0 * t, depth, h + top], text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { top: "castle".into(), dice: 16.0, w: 72.0, deep: 62.0, n: 3, slope: 40.0, tray: 90.0, rim: 20.0, bricks: true, t: 4.0, play: 0.15, tool: 0.0 }
    }
    fn cases() -> Vec<Opts> {
        let mut out = vec![];
        for top in TOPS {
            for (dice, w, deep, n, slope, tray, rim, t, tool) in [(16.0, 72.0, 62.0, 3, 40.0, 90.0, 20.0, 4.0, 0.0), (12.0, 40.0, 0.0, 1, 30.0, 60.0, 12.0, 3.0, 0.0), (25.0, 110.0, 100.0, 5, 50.0, 140.0, 30.0, 6.0, 3.0), (16.0, 0.0, 80.0, 2, 25.0, 80.0, 16.0, 3.0, 2.0), (20.0, 90.0, 0.0, 6, 45.0, 100.0, 25.0, 5.0, 0.0)] {
                let mut o = Opts { top: top.into(), dice, w, deep, n, slope, tray, rim, t, tool, ..defaults() };
                // 0 = so klein wie erlaubt
                o.w = if w > 0.0 { w } else { least_wide(&o) };
                o.deep = if deep > 0.0 { deep } else { least_deep(&o) };
                out.push(o);
            }
        }
        out
    }
    #[test]
    fn every_tower_goes_together() {
        std::thread::scope(|s| {
            for o in cases() {
                s.spawn(move || {
                    let r = tower(&o).unwrap();
                    let name = format!("{} {} {} {}", o.top, o.dice, o.n, o.t);
                    assert_eq!(clash(&r.pieces, o.t, 0.03), None, "{name}");
                    for p in &r.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                        assert!(p.lines.iter().flat_map(|l| &l.pts).all(|q| inside(&p.area, q[0], q[1])), "{name} {}", p.name);
                    }
                    if let Some((i, q)) = r.text {
                        assert!(r.pieces[i].name == "diceFront" && [[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&r.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
                        // kein Stein im Feld
                        assert!(r.pieces[i].lines.iter().flat_map(|l| &l.pts).all(|p| p[0] < q[0] || p[0] > q[2] || p[1] < q[1] || p[1] > q[3]), "{name}");
                    }
                });
            }
        });
    }
    /// Eine Kugel um den Würfel (Ø = Raumdiagonale) kommt von oben bis in die Ablage, ohne je bergauf zu müssen; und ohne die Bretter
    /// zu berühren fällt keiner gerade durch
    #[test]
    fn a_die_gets_through_and_never_falls_straight() {
        std::thread::scope(|sc| {
            for o in cases().into_iter().filter(|o| o.top == "flat") {
                sc.spawn(move || {
                    let r = tower(&o).unwrap();
                    let name = format!("{} {}", o.dice, o.n);
                    let rad = 3f64.sqrt() / 2.0 * o.dice;
                    // alles zwischen den Seiten als Rechteck in y und z
                    let solid: Vec<Vec<XY>> = r.pieces.iter().filter(|p| p.name != "diceSide").map(|p| {
                        let (b, at) = (span(&p.area), p.at[0]);
                        [[b[1], 0.0], [b[3], 0.0], [b[3], o.t], [b[1], o.t]].map(|q| { let w = at.at(0.0, q[0], q[1]); [w[1], w[2]] }).to_vec()
                    }).collect();
                    let free = |c: XY| solid.iter().map(|s| -crate::motifs::gap(s, c)).fold(f64::MAX, f64::min);
                    let (ny, nz) = (r.size[1] as usize + 1, r.size[2] as usize + 30);
                    let ok: Vec<bool> = (0..ny * nz).map(|k| free([(k % ny) as f64, (k / ny) as f64]) > rad + 0.05).collect();
                    let m = (1.2 * o.t).max(6.0);
                    let (y0, y1) = (m + 2.0 * o.t + o.tray, m + 2.0 * o.t + o.tray + o.deep);
                    let mut seen = vec![false; ny * nz];
                    let mut todo: Vec<usize> = (0..ny).filter(|y| (*y as f64) > y0 + rad && (*y as f64) < y1 - rad).map(|y| (nz - 1) * ny + y).filter(|k| ok[*k]).collect();
                    assert!(!todo.is_empty(), "{name}");
                    let mut out = false;
                    while let Some(k) = todo.pop() {
                        if std::mem::replace(&mut seen[k], true) {
                            continue;
                        }
                        let (y, z) = (k % ny, k / ny);
                        out |= (y as f64) < y0 - 0.6 * o.tray && (z as f64) < m + o.t + rad + 3.0;
                        for (dy, dz) in [(1i64, 0i64), (-1, 0), (0, -1), (1, -1), (-1, -1)] {
                            let (a, b) = (y as i64 + dy, z as i64 + dz);
                            if a >= 0 && b >= 0 && (a as usize) < ny && ok[b as usize * ny + a as usize] {
                                todo.push(b as usize * ny + a as usize);
                            }
                        }
                    }
                    assert!(out, "{name}: stuck");
                    // jede senkrechte Linie im Turm trifft ab zwei Brettern auf Holz, auch neben der Lücke eines Bretts
                    for k in 1..60 {
                        let y = y0 + o.deep * k as f64 / 60.0;
                        let hits = (0..r.size[2] as usize).filter(|z| *z as f64 > m + o.t + 1.0 && free([y, *z as f64]) < 0.0).count();
                        assert!(hits > 0, "{name}: open at {y}");
                    }
                });
            }
        });
    }
    /// von Hand: Tiefe 6 + 4 + 90 + 4 + 62 + 4 + 6 = 176, Breite 72 + 8
    #[test]
    fn sizes_by_hand() {
        let r = tower(&defaults()).unwrap();
        assert!((r.size[0] - 80.0).abs() < 1e-9 && (r.size[1] - 176.0).abs() < 1e-9, "{:?}", r.size);
        assert!(r.size[2] > 180.0 && r.size[2] < 200.0, "{:?}", r.size);
        assert_eq!(r.pieces.iter().filter(|p| p.name == "diceRamp").count(), 3);
        // Mauersteine auf allen vier Wänden, rechts und links gespiegelt
        assert!(r.pieces[..4].iter().all(|p| p.lines.len() > 8), "{:?}", r.pieces[..4].iter().map(|p| p.lines.len()).collect::<Vec<_>>());
        assert_eq!(tower(&Opts { deep: 50.0, ..defaults() }).unwrap_err(), "narrow");
        assert!(tower(&Opts { bricks: false, ..defaults() }).unwrap().pieces.iter().all(|p| p.lines.is_empty()));
    }
}
