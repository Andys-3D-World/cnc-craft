//! SPIELBRETTER: Mühle, Dame (8 × 8, auch für Schach, und 10 × 10), Solitär (33 oder 37 Löcher) und Tic-Tac-Toe, dazu die Steine.
//! Linien werden geritzt, dunkle Felder graviert. Beim Solitär liegt eine Lochplatte auf einer Grundplatte; jeder Stein ist aus zwei
//! Scheiben geleimt, die untere sitzt im Loch. In der 3D-Ansicht steht das Spiel in der Anfangsstellung.
use crate::flatkit::{area_of, circle, cut, moved, rect, ribbon, round_rect, union, XY};
use crate::kit::{plate, Piece, Place};
use crate::nameconnect::ScoreLine;
use crate::polyclip::Multi;

pub const GAMES: [&str; 12] = ["mill", "morris3", "draughts", "draughts10", "reversi", "go9", "go13", "fox", "mancala", "solitaire", "solitaire37", "ttt"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub game: String,
    /// Kante des Bretts
    pub size: f64,
    pub t: f64,
    /// Luft der Steine in den Löchern (Solitär)
    pub play: f64,
    pub radius: f64,
    /// Steine mit ausschneiden; Rahmen auf dem Brett
    pub men: bool,
    pub rim: bool,
    /// Mancala: so viele gelochte Schichten übereinander
    pub layers: usize,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub pieces: Vec<Piece>,
    /// Abstand der Felder, Durchmesser eines Steins (Solitär: des Lochs)
    pub cell: f64,
    pub man: f64,
    /// Steine je Seite
    pub count: usize,
    /// Steine der anderen Seite, wenn es dort andere sind (Fuchs, Go)
    pub other: usize,
    /// auf welchem Stück und wo ein Name Platz hat
    pub text: (usize, [f64; 4]),
}

/// Punkte der Mühle auf einem Raster von 0 bis 6
fn mill_points() -> Vec<XY> {
    let mut out = vec![];
    for k in 0..3 {
        let (a, b) = (k as f64, 6.0 - k as f64);
        out.extend([[a, a], [3.0, a], [b, a], [b, 3.0], [b, b], [3.0, b], [a, b], [a, 3.0]]);
    }
    out
}
fn solitaire_points(all: bool) -> Vec<XY> {
    let mut out = vec![];
    for y in -3i32..=3 {
        for x in -3i32..=3 {
            if x.abs() <= 1 || y.abs() <= 1 || (all && x.abs() == 2 && y.abs() == 2) {
                out.push([x as f64, y as f64]);
            }
        }
    }
    out
}

pub fn game(o: &Opts) -> Result<Game, String> {
    let (s, t) = (o.size, o.t);
    let m = (s * 0.08).max(10.0);
    let f = s - 2.0 * m;
    let round = o.game.starts_with("solitaire");
    // Ecken höchstens so rund, dass das Spielfeld ganz bleibt (Solitär darf rund sein, seine Ecken sind leer)
    let r = o.radius.min(if round { s / 2.0 } else { 3.0 * m });
    let body = || area_of(round_rect(0.0, 0.0, s, s, r));
    let mut out = Game::default();
    let mut board = Piece::new("gameBoard", body(), vec![Place::flat([0.0; 3])]);
    let disc = |d: f64| area_of(circle([d / 2.0, d / 2.0], d / 2.0));
    // zwei Sorten Steine: heller mit einem Ring, dunkler mit gravierter Fläche
    let ring = |d: f64, a: f64, b: f64| cut(area_of(circle([d / 2.0, d / 2.0], d * a)), &[area_of(circle([d / 2.0, d / 2.0], d * b))]);
    let men = |d: f64, light: &[XY], dark: &[XY], z: f64| -> Result<Vec<Piece>, String> {
        let at = |p: &[XY]| p.iter().map(|q| Place::flat([q[0] - d / 2.0, q[1] - d / 2.0, z])).collect::<Vec<_>>();
        let mut inner = ring(d, 0.40, 0.32)?;
        inner.extend(area_of(circle([d / 2.0, d / 2.0], d * 0.26)));
        Ok(vec![Piece { marks: ring(d, 0.36, 0.28)?, ..Piece::new("gameLight", disc(d), at(light)) }, Piece { marks: inner, ..Piece::new("gameDark", disc(d), at(dark)) }])
    };
    let mut rest: Vec<Piece> = vec![];
    let mut top = t;
    match o.game.as_str() {
        g if crate::moregames::GAMES.contains(&g) => {
            let base = crate::moregames::Base { s, m, t, radius: o.radius, tool: o.tool, layers: o.layers };
            let more = crate::moregames::more(g, &base, &|d, light, dark| {
                let at = |p: &[[f64; 3]]| p.iter().map(|q| Place::flat([q[0] - d / 2.0, q[1] - d / 2.0, q[2]])).collect::<Vec<_>>();
                let mut two = men(d, &[], &[], 0.0)?;
                (two[0].at, two[1].at) = (at(light), at(dark));
                Ok(two)
            })?;
            (out.cell, out.man, out.count, out.other) = (more.cell, more.man, more.count[0], more.count[1]);
            if !more.own.is_empty() {
                // eigenes Brett aus Boden und Schichten; der Name steht vorn auf der obersten
                out.text = (0, [m.max(o.radius.min(m)), m * 0.2, s - m, m * 0.8]);
                out.pieces = more.own;
                return Ok(out);
            }
            (board.marks, board.lines) = (more.marks, more.lines);
            rest = more.rest;
        }
        "draughts" | "draughts10" => {
            let n = if o.game == "draughts" { 8 } else { 10 };
            let c = f / n as f64;
            let mid = |i: usize, j: usize| [m + (i as f64 + 0.5) * c, m + (j as f64 + 0.5) * c];
            let dark: Vec<(usize, usize)> = (0..n).flat_map(|j| (0..n).map(move |i| (i, j))).filter(|(i, j)| (i + j) % 2 == 0).collect();
            // unten links ist ein dunkles Feld
            board.marks = dark.iter().flat_map(|(i, j)| rect(m + *i as f64 * c, m + *j as f64 * c, m + (i + 1) as f64 * c, m + (j + 1) as f64 * c)).collect();
            board.lines.push(ScoreLine { pts: vec![[m, m], [m + f, m], [m + f, m + f], [m, m + f], [m, m]], closed: true });
            let rows = n / 2 - 1;
            let a: Vec<XY> = dark.iter().filter(|q| q.1 < rows).map(|q| mid(q.0, q.1)).collect();
            let b: Vec<XY> = dark.iter().filter(|q| q.1 >= n - rows).map(|q| mid(q.0, q.1)).collect();
            (out.cell, out.man, out.count) = (c, c * 0.78, a.len());
            rest = men(out.man, &a, &b, t)?;
        }
        "solitaire" | "solitaire37" => {
            let c = f / 7.0;
            let d = (c * 0.62).max(o.tool + 0.5);
            let at: Vec<XY> = solitaire_points(o.game == "solitaire37").iter().map(|q| [s / 2.0 + q[0] * c, s / 2.0 + q[1] * c]).collect();
            board.area = plate(body(), &at.iter().map(|q| area_of(circle(*q, d / 2.0))).collect::<Vec<_>>())?;
            board.at = vec![Place::flat([0.0, 0.0, t])];
            rest.push(Piece::new("gameBase", body(), vec![Place::flat([0.0; 3])]));
            (out.cell, out.man, out.count) = (c, d, at.len() - 1);
            let e = d - o.play;
            // die Mitte bleibt am Anfang frei; je Stein zwei Scheiben übereinander
            let spots = at.iter().filter(|q| (q[0] - s / 2.0).hypot(q[1] - s / 2.0) > c / 2.0);
            let places = spots.flat_map(|q| [t, 2.0 * t].map(|z| Place::flat([q[0] - e / 2.0, q[1] - e / 2.0, z]))).collect();
            rest.push(Piece { tint: Some([0x7a, 0x3b, 0x1e]), ..Piece::new("gamePeg", disc(e), places) });
            top = 2.0 * t;
        }
        "ttt" => {
            let c = f / 3.0;
            for k in 1..3 {
                let q = m + k as f64 * c;
                board.lines.push(ScoreLine { pts: vec![[m, q], [m + f, q]], closed: false });
                board.lines.push(ScoreLine { pts: vec![[q, m], [q, m + f]], closed: false });
            }
            let d = c * 0.7;
            let w = (d * 0.24).max(o.tool.max(3.0));
            // X aus zwei Balken mit runden Enden, O ein Ring in derselben Breite
            let k = (d - w) / 2.0 * std::f64::consts::FRAC_1_SQRT_2;
            let bar = |g: f64| ribbon(&[[-k, -k * g], [k, k * g]], w);
            let caps: Vec<Multi> = [[-k, -k], [k, k], [-k, k], [k, -k]].iter().map(|q| area_of(circle(*q, w / 2.0))).collect();
            let x = moved(&union(union(bar(1.0), &[bar(-1.0)])?, &caps)?, [d / 2.0, d / 2.0]);
            let ring = cut(disc(d), &[area_of(circle([d / 2.0, d / 2.0], d / 2.0 - w))])?;
            // fünf je Seite; vier stehen im Feld, der Rest wartet daneben
            let spot = |i: f64, j: f64| Place::flat([m + (i + 0.5) * c - d / 2.0, m + (j + 0.5) * c - d / 2.0, t]);
            let wait = |k: usize, side: f64| Place::flat([if side < 0.0 { -d - 8.0 } else { s + 8.0 }, m + k as f64 * (d + 6.0), 0.0]);
            rest.push(Piece { tint: Some([0x7a, 0x3b, 0x1e]), ..Piece::new("gameX", x, vec![spot(1.0, 1.0), spot(0.0, 2.0), wait(0, -1.0), wait(1, -1.0), wait(2, -1.0)]) });
            rest.push(Piece::new("gameO", ring, vec![spot(2.0, 0.0), spot(0.0, 1.0), wait(0, 1.0), wait(1, 1.0), wait(2, 1.0)]));
            (out.cell, out.man, out.count) = (c, d, 5);
        }
        _ => {
            let c = f / 7.0;
            let at = |q: XY| [m + (q[0] + 0.5) * c, m + (q[1] + 0.5) * c];
            let p = mill_points();
            for k in 0..3 {
                let mut l: Vec<XY> = [0, 2, 4, 6].iter().map(|i| at(p[k * 8 + i])).collect();
                l.push(l[0]);
                board.lines.push(ScoreLine { pts: l, closed: true });
            }
            for i in [1, 3, 5, 7] {
                board.lines.push(ScoreLine { pts: vec![at(p[i]), at(p[16 + i])], closed: false });
            }
            board.marks = p.iter().flat_map(|q| area_of(circle(at(*q), (c * 0.09).max(1.5)))).collect();
            // neun Steine je Seite, mitten im Spiel
            let of = |i: &[usize]| i.iter().map(|i| at(p[*i])).collect::<Vec<XY>>();
            (out.cell, out.man, out.count) = (c, c * 0.72, 9);
            rest = men(out.man, &of(&[0, 1, 10, 12, 17, 18, 7, 21, 13]), &of(&[2, 4, 8, 9, 20, 23, 5, 15, 19]), t)?;
        }
    }
    // runde Ecken nehmen dem Namen links und rechts Platz
    let y0 = m * 0.22;
    let x0 = m.max(r - (r * r - (r - y0).max(0.0).powi(2)).max(0.0).sqrt() + 3.0);
    let place = [x0, y0, s - x0, m * 0.78];
    if o.rim && !round {
        let inner = area_of(round_rect(m - 1.0, m - 1.0, s - m + 1.0, s - m + 1.0, 0.0));
        rest.insert(0, Piece::new("gameRim", cut(body(), &[inner])?, vec![Place::flat([0.0, 0.0, top])]));
        out.text = (1, place);
    } else {
        out.text = (0, place);
    }
    if !o.men {
        rest.retain(|p| p.name == "gameRim" || p.name == "gameBase");
    }
    out.pieces = std::iter::once(board).chain(rest).collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, thinnest};
    use crate::kit::{clash, inside};

    fn opts(game: &str) -> Opts {
        Opts { game: game.into(), size: 300.0, t: 4.0, play: 0.6, radius: 8.0, men: true, rim: true, layers: 3, tool: 0.0 }
    }
    #[test]
    fn every_game_can_be_set_up() {
        for g in GAMES {
            for (size, radius, rim, tool) in [(300.0, 8.0, true, 0.0), (180.0, 90.0, false, 0.0), (420.0, 0.0, true, 3.0)] {
                let b = game(&Opts { size, radius, rim, tool, ..opts(g) }).unwrap();
                let name = format!("{g} {size}");
                assert!(b.pieces.iter().all(|p| p.area.len() == 1), "{name}");
                assert_eq!(clash(&b.pieces, 4.0, 0.03), None, "{name}");
                for p in &b.pieces {
                    assert!(p.marks.iter().flatten().flatten().all(|q| inside(&p.area, q[0], q[1])), "{name} {}", p.name);
                    assert!(p.lines.iter().flat_map(|l| &l.pts).all(|q| inside(&p.area, q[0], q[1])), "{name} {}", p.name);
                    assert!(thinnest(&p.area).map_or(9.0, |x| x.0) > 2.9, "{name} {}", p.name);
                }
                // der Platz für den Namen liegt auf dem Stück
                let (i, q) = b.text;
                assert!([[q[0], q[1]], [q[2], q[1]], [q[2], q[3]], [q[0], q[3]]].iter().all(|c| inside(&b.pieces[i].area, c[0], c[1])), "{name}: {q:?}");
            }
        }
    }
    /// Zahlen aus den Spielregeln
    #[test]
    fn numbers_of_the_rules() {
        let men = |g: &str| { let b = game(&opts(g)).unwrap(); (b.count, b.pieces.iter().filter(|p| p.name != "gameBoard" && p.name != "gameRim" && p.name != "gameBase").map(|p| p.at.len()).sum::<usize>()) };
        assert_eq!(men("mill"), (9, 18));
        assert_eq!(men("draughts"), (12, 24));
        assert_eq!(men("draughts10"), (20, 40));
        // 32 und 36 Steine aus je zwei Scheiben
        assert_eq!(men("solitaire"), (32, 64));
        assert_eq!(men("solitaire37"), (36, 72));
        assert_eq!(men("ttt"), (5, 10));
        assert_eq!(mill_points().len(), 24);
        // die dunklen Felder sind genau die Hälfte: Feld 300 − 2 · 24 = 252
        let b = game(&opts("draughts")).unwrap();
        assert!((material(&b.pieces[0].marks) - 252.0 * 252.0 / 2.0).abs() < 1e-6);
        assert_eq!(game(&Opts { men: false, ..opts("solitaire") }).unwrap().pieces.len(), 2);
    }
}
