//! WEINREGAL in zwei Arten: `holes` = zwei Platten mit runden Löchern, dazwischen Bretter mit Zapfen; `grid` = Fächer aus Brettern, die mit
//! halben Schlitzen ineinander stecken. Vorn ist y = 0, unten z = 0, links x = 0.
use crate::flatkit::{area_of, circle, rect, round_rect, slot, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 2] = ["holes", "grid"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub cols: usize,
    pub rows: usize,
    /// Durchmesser der Löcher oder Weite der Fächer
    pub hole: f64,
    /// Steg zwischen zwei Löchern
    pub web: f64,
    /// Abstand der beiden Platten oder Tiefe der Fächer
    pub deep: f64,
    pub t: f64,
    /// Löcher versetzt wie eine Bienenwabe
    pub comb: bool,
    /// Streifen oben für einen Text, 0 = keiner
    pub head: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Rack {
    pub pieces: Vec<Piece>,
    pub bottles: usize,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    /// Feld für den Text auf dem ersten Teil
    pub text: Option<[f64; 4]>,
}

pub fn rack(o: &Opts) -> Result<Rack, String> {
    if o.kind == "grid" { grid(o) } else { holes(o) }
}
fn holes(o: &Opts) -> Result<Rack, String> {
    let (t, d, tool) = (o.t, o.hole, o.tool);
    let (cols, rows) = (o.cols.max(1), o.rows.max(1));
    // vom Rand: Steg, Brett, Steg, dann kommen die Löcher
    let e = (1.5 * t).max(9.0);
    let m = e + t + (1.2 * t).max(6.0);
    let p = d + o.web;
    let comb = o.comb && cols > 1;
    let step = if comb { p * 3f64.sqrt() / 2.0 } else { p };
    // unten ein Sockel mit Bogen: so steht das Regal auf zwei Füßen
    let foot = (2.0 * t).max(12.0);
    let w = 2.0 * m + cols as f64 * d + (cols - 1) as f64 * o.web;
    let body = foot + 2.0 * m + d + (rows - 1) as f64 * step;
    let h = body + o.head;
    let mut at: Vec<XY> = vec![];
    for j in 0..rows {
        let odd = comb && j % 2 == 1;
        for i in 0..cols - usize::from(odd) {
            at.push([m + d / 2.0 + i as f64 * p + if odd { p / 2.0 } else { 0.0 }, foot + m + d / 2.0 + j as f64 * step]);
        }
    }
    // Bretter: links und rechts stehend, unten und oben liegend dazwischen
    let (z0, z1) = (foot + e, body - e);
    let (tall, wide) = (z1 - z0, w - 2.0 * (e + t) - 2.0);
    let (up, across) = (tabs(tall, 110.0, t), tabs(wide, 110.0, t));
    let x0 = e + t + 1.0;
    let mut cuts: Vec<Multi> = at.iter().map(|c| area_of(circle(*c, d / 2.0))).collect();
    for x in [e + t / 2.0, w - e - t / 2.0] {
        cuts.extend(mortises([x, z0], true, &up, t, o.play, tool));
    }
    for z in [z0 + t / 2.0, z1 - t / 2.0] {
        cuts.extend(mortises([x0, z], false, &across, t, o.play, tool));
    }
    let leg = (0.14 * w).max(3.0 * t).min(0.3 * w);
    cuts.push(area_of(round_rect(leg, -foot, w - leg, foot * 0.6, foot * 0.6)));
    let face = plate(area_of(round_rect(0.0, 0.0, w, h, (0.06 * w).clamp(5.0, 25.0))), &cuts)?;
    // ein Brett `len` lang, Zapfen vorn und hinten; x = Tiefe, y = Länge
    let board = |len: f64, at: &[XY]| -> Result<Multi, String> {
        let back: Vec<XY> = at.iter().map(|q| [len - q[1], len - q[0]]).collect();
        let mut tn = tenons([o.deep, 0.0], [o.deep, len], at, t);
        tn.extend(tenons([0.0, len], [0.0, 0.0], &back, t));
        with_tenons(rect(0.0, 0.0, o.deep, len), &tn, tool)
    };
    let side = board(tall, &up)?;
    let shelf = board(wide, &across)?;
    // liegend: die Länge geht nach rechts, die Tiefe nach hinten
    let lie = |z: f64| Place { o: [x0, t, z + t], u: [0.0, 1.0, 0.0], v: [1.0, 0.0, 0.0] };
    Ok(Rack {
        pieces: vec![
            Piece::new("wineFace", face.clone(), vec![Place::front([0.0, t, 0.0])]),
            Piece::new("wineFace", face, vec![Place::front([0.0, 2.0 * t + o.deep, 0.0])]),
            Piece::new("wineSide", side, vec![Place::side([e, t, z0]), Place::side([w - e - t, t, z0])]),
            Piece::new("wineShelf", shelf, vec![lie(z0), lie(z1 - t)]),
        ],
        bottles: at.len(),
        size: [w, o.deep + 2.0 * t, h],
        text: (o.head >= 10.0).then(|| [m, body - 0.1 * o.head, w - m, h - 0.25 * o.head]),
    })
}
fn grid(o: &Opts) -> Result<Rack, String> {
    let (t, c, d) = (o.t, o.hole, o.deep);
    let (cols, rows) = (o.cols.max(1), o.rows.max(1));
    // Überstand hinter der letzten Kreuzung
    let e = (2.0 * t).max(18.0);
    let len = |n: usize| n as f64 * c + (n + 1) as f64 * t + 2.0 * e;
    let mid = |i: usize| e + i as f64 * (c + t) + t / 2.0;
    let (w, h) = (len(cols), len(rows));
    let (s, half) = ((t + o.play) / 2.0, d / 2.0);
    // Brett: x = Tiefe, y = Länge; Schlitze von vorn (stehende) oder von hinten (liegende) bis zur Mitte
    let board = |l: f64, n: usize, front: bool| -> Result<Multi, String> {
        let cuts: Vec<Multi> = (0..=n)
            .map(|i| {
                let m = mid(i);
                area_of(if front { slot(-1.0, m - s, half + o.play / 2.0, m + s, o.tool, [false, true, true, false]) } else { slot(half - o.play / 2.0, m - s, d + 1.0, m + s, o.tool, [true, false, false, true]) })
            })
            .collect();
        plate(area_of(round_rect(0.0, 0.0, d, l, (0.5 * e).min(12.0))), &cuts)
    };
    Ok(Rack {
        pieces: vec![
            Piece::new("wineSide", board(h, rows, true)?, (0..=cols).map(|i| Place::side([mid(i) - t / 2.0, 0.0, 0.0])).collect()),
            Piece::new("wineShelf", board(w, cols, false)?, (0..=rows).map(|i| Place { o: [0.0, 0.0, mid(i) + t / 2.0], u: [0.0, 1.0, 0.0], v: [1.0, 0.0, 0.0] }).collect()),
        ],
        bottles: cols * rows,
        size: [w, d, h],
        text: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { kind: "holes".into(), cols: 3, rows: 3, hole: 90.0, web: 14.0, deep: 160.0, t: 6.0, comb: false, head: 45.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_rack_goes_together() {
        for kind in KINDS {
            for comb in [false, true] {
                for (cols, rows, hole, web, deep, t, tool, head) in [(3, 3, 90.0, 14.0, 160.0, 6.0, 0.0, 45.0), (1, 4, 85.0, 12.0, 120.0, 4.0, 0.0, 0.0), (5, 2, 100.0, 20.0, 200.0, 12.0, 6.0, 60.0), (2, 1, 90.0, 14.0, 180.0, 9.0, 4.0, 0.0)] {
                    let o = Opts { kind: kind.into(), comb, cols, rows, hole, web, deep, t, tool, head, ..defaults() };
                    let r = rack(&o).unwrap();
                    let name = format!("{kind} {comb} {cols} × {rows}");
                    assert_eq!(clash(&r.pieces, t, 0.03), None, "{name}");
                    assert_eq!(r.bottles, cols * rows - if comb && kind == "holes" && cols > 1 { rows / 2 } else { 0 }, "{name}");
                    for p in &r.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 5.5, "{name} {}: {th:?}", p.name);
                    }
                    if let Some(q) = r.text {
                        assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&r.pieces[0].area, q[k[0]], q[k[1]])) && q[3] - q[1] > 25.0, "{name}: {q:?}");
                    }
                }
            }
        }
    }
    /// von Hand: 6 mm, 3 × 3 Löcher Ø 90 mit Steg 14: Rand 9 + 6 + 7,2 = 22,2; breit 44,4 + 270 + 28 = 342,4
    /// Fächer: 3 · 90 + 4 · 6 + 2 · 18 = 330
    #[test]
    fn sizes_by_hand() {
        let r = rack(&defaults()).unwrap();
        assert!((r.size[0] - 342.4).abs() < 1e-9 && r.size[1] == 172.0 && (r.size[2] - (342.4 + 12.0 + 45.0)).abs() < 1e-9, "{:?}", r.size);
        let b = span(&r.pieces[0].area);
        assert!((b[2] - r.size[0]).abs() < 1e-6 && (b[3] - r.size[2]).abs() < 1e-6);
        let g = rack(&Opts { kind: "grid".into(), ..defaults() }).unwrap();
        assert_eq!((g.size, g.pieces[0].at.len(), g.pieces[1].at.len()), ([330.0, 160.0, 330.0], 4, 4));
        // jedes Fach ist genau so weit wie gewünscht
        assert_eq!(g.pieces[0].at[1].o[0] - g.pieces[0].at[0].o[0] - 6.0, 90.0);
    }
}
