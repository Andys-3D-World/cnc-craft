//! VIER IN EINER REIHE: ein stehendes Gitter mit Schächten, in die abwechselnd Steine fallen. Zwei gleiche Platten mit runden
//! Fenstern, dazwischen schmale Trennleisten. Unten liegt ein Riegel hochkant zwischen den Platten auf kurzen Klötzen: Zieht man ihn
//! zur Seite heraus, fallen alle Steine zwischen den Beinen auf den Tisch. Zwei Füße stecken von unten in den Beinen.
//! Welt: x nach rechts, y nach hinten, z nach oben; die Vorderseite ist y = 0, der Tisch z = 0.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, cut, filleted, rect, slot, soften, tidy, XY};
use crate::kit::{mortises, plate, tenons, with_tenons, Piece, Place, V3};
use crate::polyclip::Multi;

pub const SIGNS: [&str; ALL.len() + 3] = join(&["moon", "ring", "none"], &[]);
/// so viel Luft hat ein Stein links und rechts zusammen und in der Dicke
const AIR: f64 = 1.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub cols: usize,
    pub rows: usize,
    /// Ø der Steine
    pub d: f64,
    /// Zeichen auf den beiden Sorten Steine
    pub signs: [String; 2],
    pub men: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Namen
    pub text: Option<(usize, [f64; 4])>,
    /// Steine je Sorte
    pub count: [usize; 2],
    pub size: V3,
}

/// Zeichen auf einem Stein, Mitte (0, 0)
fn sign(id: &str, d: f64) -> Multi {
    match id {
        "none" => vec![],
        "ring" => cut(area_of(circle([0.0; 2], 0.3 * d)), &[area_of(circle([0.0; 2], 0.2 * d))]).unwrap_or_default(),
        _ => crate::boxpattern::tile(id).map(|q| area_of(tidy(soften(&crate::motifs::put(&q, [0.0; 2], 0.58 * d, 0.0), 0.0, 0.02 * d)))).unwrap_or_default(),
    }
}
/// Steine in den Schächten für die 3D-Ansicht: je Schacht von unten nach oben
fn started(cols: usize, rows: usize) -> Vec<(usize, usize, usize)> {
    const PLAY: [&str; 7] = ["", "b", "ab", "abab", "baab", "a", ""];
    let mut out = vec![];
    for (i, s) in PLAY.iter().enumerate() {
        let c = i as i64 + (cols as i64 - 7) / 2;
        if c >= 0 && (c as usize) < cols {
            out.extend(s.bytes().take(rows).enumerate().map(|(r, k)| (c as usize, r, (k == b'b') as usize)));
        }
    }
    out
}

pub fn game(o: &Opts) -> Result<Game, String> {
    let (t, tool, p, d, c, r) = (o.t, o.tool, o.play, o.d, o.cols.max(1), o.rows.max(2));
    let gap = t + AIR;
    let (pitch, hole) = (d + AIR + t, 0.76 * d);
    // Holz neben den Schlitzen der Trennleisten
    if (pitch - hole - t - p) / 2.0 < 2.0 || d < 4.0 * t {
        return Err("small".into());
    }
    // --- Maße: Rand mit dem Fuß darin, Luft unter dem Gitter, Klotz, Riegel, Spielfeld
    let web = (0.9 * t).max(5.0);
    let m = t + 2.0 * web;
    let w = 2.0 * m + c as f64 * pitch + t;
    let clear = d + 4.0;
    let under = 0.3 * web;
    let block = (2.6 * t).max(11.0);
    let z_bar = clear + under + block;
    let bar = (2.5 * t).max(12.0);
    let z0 = z_bar + bar;
    let top = z0 + (r as f64 + 0.35) * d;
    let x_wall = |i: usize| m + i as f64 * pitch;
    let x_mid = |i: usize| x_wall(i) + t + (d + AIR) / 2.0;
    // --- Trennleisten zwischen den Platten: Zapfen dort, wo die Fenster am weitesten weg sind
    let lift = 0.6;
    let long = (0.42 * d).max(2.0 * t).min(0.6 * d);
    let mut knots = vec![1, r / 2, r - 1];
    knots.dedup();
    let at: Vec<XY> = knots.iter().map(|k| *k as f64 * d - lift).map(|z| [z - long / 2.0, z + long / 2.0]).collect();
    let rib = |h: f64, at: &[XY]| -> Result<Multi, String> {
        let mut q = tenons([gap, 0.0], [gap, h], at, t);
        q.extend(tenons([0.0, h], [0.0, 0.0], &at.iter().rev().map(|a| [h - a[1], h - a[0]]).collect::<Vec<_>>(), t));
        with_tenons(rect(0.0, 0.0, gap, h), &q, tool)
    };
    let wall_h = top - z0 - lift;
    let walls = Piece::new("frwWall", rib(wall_h, &at)?, (0..=c).map(|i| Place::side([x_wall(i), t, z0 + lift])).collect());
    // --- Klötze unter dem Riegel, außen und zwei dazwischen
    let spots: Vec<usize> = if c >= 6 { vec![0, c / 3, c - c / 3, c] } else { vec![0, c] };
    let bt = [[0.2 * block, 0.8 * block]];
    let blocks = Piece::new("frwBlock", rib(block, &bt)?, spots.iter().map(|i| Place::side([x_wall(*i), t, z_bar - block])).collect());
    // --- Füße: Platten und Fuß greifen je zur Hälfte ineinander
    let (foot_h, cross) = (1.15 * clear, 0.55 * clear);
    let mid = t + gap / 2.0;
    let b = (0.21 * top).max(0.8 * foot_h).max(mid + 3.0 * t);
    let prong = mid + (1.8 * t).max(9.0);
    let (toe, arch) = ((0.3 * b).max(10.0), (0.12 * foot_h).min(6.0));
    let ring = [([-b, 0.0], 0.0), ([toe - b, 0.0], 0.0), ([toe - b + arch, arch], 3.0), ([b - toe - arch, arch], 3.0), ([b - toe, 0.0], 0.0), ([b, 0.0], 0.0), ([b, 0.25 * foot_h], 6.0), ([prong, foot_h], 4.0), ([-prong, foot_h], 4.0), ([-b, 0.25 * foot_h], 6.0)];
    let bite = area_of(slot(-mid - p / 2.0, cross, mid + p / 2.0, foot_h + 1.0, tool, [true, true, false, false]));
    let feet = Piece::new("frwFoot", plate(area_of(filleted(&ring)), &[bite])?, [web, w - web - t].iter().map(|x| Place::side([*x, mid, 0.0])).collect());
    // --- die beiden Platten
    let body = filleted(&[([0.0, 0.0], 0.0), ([m + t, 0.0], 0.0), ([m + t, clear], 0.35 * d), ([w - m - t, clear], 0.35 * d), ([w - m - t, 0.0], 0.0), ([w, 0.0], 0.0), ([w, top], 8.0), ([0.0, top], 8.0)]);
    let mut off: Vec<Multi> = vec![];
    for x in [web, w - web - t] {
        off.push(area_of(slot(x - p / 2.0, -1.0, x + t + p / 2.0, cross + 0.3, tool, [false, false, true, true])));
    }
    for i in 0..=c {
        off.extend(mortises([x_wall(i) + t / 2.0, z0 + lift], true, &at, t, p, tool));
    }
    for i in &spots {
        off.extend(mortises([x_wall(*i) + t / 2.0, z_bar - block], true, &bt, t, p, tool));
    }
    for i in 0..c {
        off.extend((0..r).map(|k| area_of(circle([x_mid(i), z0 + (k as f64 + 0.5) * d], hole / 2.0))));
        // oben eine Mulde für die Finger
        off.push(area_of(circle([x_mid(i), top + 0.1 * d], 0.32 * d)));
    }
    let body = cut(area_of(body), &off)?;
    if body.len() != 1 {
        return Err("small".into());
    }
    let front = Piece::new("frwFront", body.clone(), vec![Place::front([0.0, t, 0.0])]);
    let back = Piece::new("frwBack", body, vec![Place::front([0.0, 2.0 * t + gap, 0.0])]);
    // --- Riegel: rechts ein größerer Griff, der am letzten Schacht anstößt
    let (x0, x1) = (m, w - m + 0.8);
    let more = 4.0;
    let (grip, r_grip) = (w + 24.0, bar / 2.0 + more);
    let key = filleted(&[([0.0, 0.0], 2.0), ([x1 - x0, 0.0], 0.0), ([x1 - x0, -more], 1.5), ([grip - x0, -more], r_grip), ([grip - x0, bar + more], r_grip), ([x1 - x0, bar + more], 1.5), ([x1 - x0, bar], 0.0), ([0.0, bar], 2.0)]);
    let key = cut(area_of(key), &[area_of(circle([grip - x0 - r_grip, bar / 2.0], 0.5 * r_grip))])?;
    let key = Piece::new("frwBar", key, vec![Place::front([x0, t + (gap + t) / 2.0, z_bar])]);
    let mut out = Game { size: [grip, 2.0 * b, top], ..Default::default() };
    // Name zwischen den beiden mittleren Klötzen
    let (l, h) = if spots.len() > 2 { (spots[1], spots[2]) } else { (0, c) };
    out.text = Some((0, [x_wall(l) + t + 5.0, clear + 4.5, x_wall(h) - 5.0, z0 - 3.0]));
    out.pieces = vec![front, back, walls, blocks, key, feet];
    // --- Steine: ein paar stecken im Gitter, der Rest liegt gestapelt davor
    if o.men {
        out.count = [(c * r).div_ceil(2), c * r / 2];
        let mut list = [Piece { tint: Some([0x7a, 0x3b, 0x1e]), ..Piece::new("frwManA", vec![], vec![]) }, Piece::new("frwManB", vec![], vec![])];
        for (i, k, who) in started(c, r) {
            list[who].at.push(Place::front([x_mid(i), t + (gap + t) / 2.0, z0 + (k as f64 + 0.5) * d]));
        }
        for (who, q) in list.iter_mut().enumerate() {
            q.area = area_of(circle([0.0; 2], d / 2.0));
            q.marks = sign(&o.signs[who], d);
            let left = out.count[who].saturating_sub(q.at.len());
            // so viele Stapel, wie neben die der anderen passen
            let stacks = ((0.42 * w / (d + 4.0)) as usize).clamp(1, left.div_ceil(6).max(1));
            let high = left.div_ceil(stacks).max(1);
            for k in 0..left {
                let x = w * if who == 0 { 0.27 } else { 0.73 } + ((k / high) as f64 - (stacks - 1) as f64 / 2.0) * (d + 4.0);
                q.at.push(Place::flat([x, -0.75 * d - 20.0, (k % high) as f64 * t]));
            }
            q.at.truncate(out.count[who]);
        }
        out.pieces.extend(list);
    }
    Ok(out)
}

pub fn preset() -> Opts {
    Opts { cols: 7, rows: 6, d: 30.0, signs: ["star".into(), "heart".into()], men: true, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_game_goes_together_and_the_men_fall_out() {
        for (cols, rows, d, t, tool) in [(7, 6, 30.0, 4.0, 0.0), (7, 6, 36.0, 4.0, 3.0), (4, 3, 24.0, 3.0, 1.0), (9, 7, 50.0, 6.0, 6.0), (5, 5, 40.0, 9.0, 6.0), (6, 4, 28.0, 5.0, 2.0)] {
            let o = Opts { cols, rows, d, t, tool, ..preset() };
            let name = format!("{cols} {rows} {d} {t} {tool}");
            let s = game(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
            for q in &s.pieces {
                assert_eq!(q.area.len(), 1, "{name} {}", q.name);
                let th = thinnest(&q.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 1.7, "{name} {}: {th:?}", q.name);
                assert!(q.marks.iter().flatten().flatten().all(|v| v[0].hypot(v[1]) < 0.38 * d), "{name}: im Fenster nicht zu sehen");
            }
            assert_eq!(s.count.iter().sum::<usize>(), cols * rows);
            assert_eq!(s.pieces[6].at.len() + s.pieces[7].at.len(), cols * rows, "{name}");
            // ohne Riegel ist jeder Schacht nach unten frei, und unter den Platten passt ein Stein durch
            let clear = d + 4.0;
            let solid: Vec<&Piece> = s.pieces.iter().filter(|q| ["frwWall", "frwBlock", "frwFoot"].contains(&q.name)).collect();
            let m = t + 2.0 * (0.9 * t).max(5.0);
            for i in 0..cols {
                let x = m + t + i as f64 * (d + 1.0 + t);
                for q in &solid {
                    for a in &q.at {
                        assert!(a.o[0] + t <= x + 1e-9 || a.o[0] >= x + d + 1.0 - 1e-9, "{name} {}", q.name);
                    }
                }
                assert!(!inside(&s.pieces[0].area, x + 0.5 * d, clear - 0.5), "{name}");
            }
            let (_, b) = s.text.unwrap();
            assert!((0..=40).all(|k| (0..=6).all(|j| inside(&s.pieces[0].area, b[0] + (b[2] - b[0]) * k as f64 / 40.0, b[1] + (b[3] - b[1]) * j as f64 / 6.0))), "{name}: {b:?}");
        }
        assert!(game(&Opts { d: 14.0, ..preset() }).is_err());
        assert!(game(&Opts { men: false, ..preset() }).unwrap().pieces.len() == 6);
    }
    /// von Hand: 7 · (30 + 1 + 4) + 4 + 2 · (4 + 2 · 5) = 277 breit; hoch 34 + 1,5 + 11 + 12 + 6,35 · 30 = 249
    #[test]
    fn sizes_by_hand() {
        let s = game(&preset()).unwrap();
        let b = span(&s.pieces[0].area);
        assert!((b[2] - b[0] - 277.0).abs() < 1e-9 && (b[3] - b[1] - 249.0).abs() < 1e-9, "{b:?}");
        assert_eq!(s.count, [21, 21]);
        // 4 mm Material + 1 mm Luft: so breit ist jede Leiste ohne ihre Zapfen
        assert_eq!(AIR, 1.0);
        // 2 Platten, 8 Leisten, 4 Klötze, Riegel, 2 Füße, 42 Steine
        assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 2 + 8 + 4 + 1 + 2 + 42);
        // der Riegel passt auf ein 300er Bett
        let k = span(&s.pieces[4].area);
        assert!(k[2] - k[0] < 290.0);
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        crate::flatkit::sheet("look.svg", &game(&preset()).unwrap().pieces.iter().map(|p| (p.area.clone(), p.marks.clone())).collect::<Vec<_>>());
    }
}
