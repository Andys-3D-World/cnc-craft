//! STIFTHALTER in drei Arten: `rack` = Platten mit Löchern zwischen zwei Seiten, `stairs` = dasselbe, jede Reihe höher als die davor,
//! `stack` = eine Form aus aufeinander geleimten Lagen mit Löchern. Vorn ist y = 0, unten z = 0, links x = 0.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, rect, round_rect, soften, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{bounds, gap, put};
use crate::polyclip::Multi;


/// Umrisse des Bechers aus Lagen: eigene aus boxpattern.rs, dahinter die aus contours.rs
pub const FORMS: [&str; ALL.len()] = join(&["circle", "hex"], &["hexagon", "butterfly"]);

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub cols: usize,
    pub rows: usize,
    /// Durchmesser der Löcher und Steg dazwischen
    pub hole: f64,
    pub web: f64,
    /// Oberseite der obersten Platte (bei `stairs` der vordersten) über dem Tisch
    pub h: f64,
    /// stairs: so viel höher ist jede Reihe
    pub rise: f64,
    /// stack: Umriss (beliebige Größe), seine größere Seite und die Tiefe der Löcher
    pub form: Vec<XY>,
    pub w: f64,
    pub sink: f64,
    pub t: f64,
    /// Brett vorn für einen Text
    pub front: bool,
    /// Form (Ø 1) in den Seiten, leer = ohne; Durchmesser
    pub motif: Vec<XY>,
    pub size: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Pens {
    pub pieces: Vec<Piece>,
    pub holes: usize,
    /// Breite, Tiefe, Höhe
    pub size: [f64; 3],
    /// Feld für den Text: Teil und Rechteck
    pub text: Option<(usize, [f64; 4])>,
    /// Größe des Motivs, 0 = passt nicht oder keins
    pub motif: f64,
}

pub fn pens(o: &Opts) -> Result<Pens, String> {
    if o.kind == "stack" { stack(o) } else { rack(o) }
}
/// Löcher im Dreiecksraster in einer Form: das Raster wird verschoben, bis am meisten hineinpassen
pub fn honey(ring: &[XY], hole: f64, web: f64) -> Vec<XY> {
    let b = bounds(ring);
    let p = hole + web;
    let row = p * 3f64.sqrt() / 2.0;
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let (ni, nj) = (((b[2] - b[0]) / p).ceil() as i64 + 1, ((b[3] - b[1]) / row).ceil() as i64 + 1);
    let mut best: Vec<XY> = vec![];
    // seitlich nur ganz oder halb versetzt: so bleibt eine spiegelgleiche Form spiegelgleich
    for sx in [0.0, 0.5] {
        for k in 0..12 {
            let sy = k as f64 / 12.0 * 2.0 * row;
            let mut at = vec![];
            for j in -nj..=nj {
                for i in -ni..=ni {
                    let c = [cx + (i as f64 + sx + if j.rem_euclid(2) == 1 { 0.5 } else { 0.0 }) * p, cy + sy + j as f64 * row];
                    if gap(ring, c) >= hole / 2.0 + web - 1e-9 {
                        at.push(c);
                    }
                }
            }
            if at.len() > best.len() {
                best = at;
            }
        }
    }
    best
}
fn stack(o: &Opts) -> Result<Pens, String> {
    let sized = |f: &[XY]| {
        let b = bounds(f);
        let k = o.w / (b[2] - b[0]).max(b[3] - b[1]);
        put(f, [-(b[0] + b[2]) / 2.0 * k, -(b[1] + b[3]) / 2.0 * k], k, 0.0)
    };
    // Spitzen etwas rund (sie brechen sonst ab), innere Ecken so weit, wie der Fräser kommt
    let form = sized(&soften(&sized(&o.form), 1.5, (o.tool / 2.0).max(0.5)));
    let at = honey(&form, o.hole, o.web);
    let rings = ((o.sink / o.t - 0.05).ceil() as usize).max(1);
    let open = plate(area_of(form.clone()), &at.iter().map(|c| area_of(circle(*c, o.hole / 2.0))).collect::<Vec<_>>())?;
    let b = bounds(&form);
    Ok(Pens {
        pieces: vec![
            Piece::new("penLayer", open, (1..=rings).map(|i| Place::flat([0.0, 0.0, i as f64 * o.t])).collect()),
            Piece::new("penBottom", area_of(form), vec![Place::flat([0.0; 3])]),
        ],
        holes: at.len(),
        size: [b[2] - b[0], b[3] - b[1], (rings + 1) as f64 * o.t],
        ..Default::default()
    })
}
fn rack(o: &Opts) -> Result<Pens, String> {
    let (t, d, web, tool) = (o.t, o.hole, o.web, o.tool);
    let (cols, rows) = (o.cols.max(1), o.rows.max(1));
    let rise = if o.kind == "stairs" { o.rise.max(0.0) } else { 0.0 };
    let steps = rise > 0.0 && rows > 1;
    let step = d + web;
    // zwischen den Seiten
    let wide = cols as f64 * d + (cols + 1) as f64 * web;
    let w = wide + 2.0 * t;
    // das Brett vorn steht mit etwas Holz davor, die Platten beginnen dahinter
    let lip = (1.2 * t).max(4.0);
    let y0 = if o.front { lip + t } else { 1.5 };
    let deep = rows as f64 * step + web;
    let depth = y0 + deep + 1.5;
    // Füße, Boden, Führung auf halber Höhe, oberste Platten; darüber steht die Seite noch `edge` hoch
    let foot = (2.0 * t).max(8.0);
    let edge = (1.5 * t).max(6.0);
    let top = |j: usize| o.h + j as f64 * rise;
    let free = o.h - 2.0 * t - foot;
    let guide = (free >= 24.0 + t).then_some(foot + t + (free - t) / 2.0);
    // Reihe j reicht von line(j) bis line(j + 1)
    let line = |j: usize| if j == 0 { y0 } else if j == rows { y0 + deep } else { y0 + web / 2.0 + j as f64 * step };
    let hole = |j: usize| y0 + web + d / 2.0 + j as f64 * step;
    let mut out = Pens { holes: cols * rows, size: [w, depth, top(rows - 1) + edge], ..Default::default() };

    // --- liegende Platte von y = a bis b mit den Löchern der Reihen `r`, Zapfen links und rechts
    let mut cuts: Vec<Multi> = vec![];
    let mut shelf = |a: f64, b: f64, z: f64, r: std::ops::Range<usize>, name: &'static str| -> Result<Piece, String> {
        let len = b - a;
        let at = tabs(len, 70.0, t);
        let back: Vec<XY> = at.iter().map(|q| [len - q[1], len - q[0]]).collect();
        let mut tn = tenons([wide, 0.0], [wide, len], &at, t);
        tn.extend(tenons([0.0, len], [0.0, 0.0], &back, t));
        cuts.extend(mortises([a, z + t / 2.0], false, &at, t, o.play, tool));
        let holes: Vec<Multi> = r.flat_map(|j| (0..cols).map(move |i| [web + d / 2.0 + i as f64 * step, hole(j) - a])).map(|c| area_of(circle(c, d / 2.0))).collect();
        Ok(Piece::new(name, plate(with_tenons(rect(0.0, 0.0, wide, len), &tn, tool)?, &holes)?, vec![Place::flat([t, a, z])]))
    };
    let mut parts = vec![shelf(y0, y0 + deep, foot, 0..0, "penBottom")?];
    if let Some(z) = guide {
        parts.push(shelf(y0, y0 + deep, z, 0..rows, "penShelf")?);
    }
    if steps {
        for j in 0..rows {
            parts.push(shelf(line(j), line(j + 1), top(j) - t, j..j + 1, "penShelf")?);
        }
    } else {
        parts.push(shelf(y0, y0 + deep, o.h - t, 0..rows, "penShelf")?);
    }

    // --- Brett vorn: reicht bis kurz unter die vorderste Platte
    if o.front {
        let hf = (0.7 * (o.h - foot)).max(12.0);
        let at = tabs(hf, 60.0, t);
        let back: Vec<XY> = at.iter().map(|q| [hf - q[1], hf - q[0]]).collect();
        let mut tn = tenons([wide, 0.0], [wide, hf], &at, t);
        tn.extend(tenons([0.0, hf], [0.0, 0.0], &back, t));
        cuts.extend(mortises([lip + t / 2.0, foot], true, &at, t, o.play, tool));
        let m = (0.12 * hf).max(2.0);
        out.text = Some((1, [m, m, wide - m, hf - m]));
        parts.insert(0, Piece::new("penFront", with_tenons(rect(0.0, 0.0, wide, hf), &tn, tool)?, vec![Place::front([t, lip + t, foot])]));
    }

    // --- Seite: Treppe oder Rechteck, unten ein Bogen zwischen zwei Füßen
    let mut e: Vec<XY> = vec![[0.0, 0.0], [depth, 0.0]];
    if steps {
        e.push([depth, top(rows - 1) + edge]);
        for j in (1..rows).rev() {
            // die Stufe beginnt etwas vor ihrer Platte, dann bleibt vor dem Zapfenloch genug Holz
            let y = line(j) - 0.6 * t;
            e.extend([[y, top(j) + edge], [y, top(j - 1) + edge]]);
        }
        e.push([0.0, top(0) + edge]);
    } else {
        e.extend([[depth, o.h + edge], [0.0, o.h + edge]]);
    }
    let r = (0.3 * step).min(6.0).min(if steps { 0.4 * rise } else { 6.0 });
    let body = area_of(soften(&e, r, (tool / 2.0).max(0.0)));
    let leg = (0.18 * depth).max(2.0 * t);
    if depth - 2.0 * leg > 10.0 {
        cuts.push(area_of(round_rect(leg, -foot, depth - leg, foot * 0.5, foot * 0.5)));
    }
    // Motiv zwischen Boden und Führung oder zwischen Führung und vorderster Platte
    if o.motif.len() > 2 && o.size > 0.0 {
        let zones = match guide {
            Some(z) => vec![[z + t, o.h - t], [foot + t, z]],
            None => vec![[foot + t, o.h - t]],
        };
        let (ya, yb) = (if o.front { lip + t } else { 0.0 }, depth);
        for z in zones {
            let s = o.size.min(z[1] - z[0] - 2.0 * t.max(4.0)).min(yb - ya - 3.0 * t.max(4.0));
            if s >= (2.0 * tool).max(8.0) {
                out.motif = out.motif.max(s);
                let m = put(&o.motif, [(ya + yb) / 2.0, (z[0] + z[1]) / 2.0], s, 0.0);
                cuts.push(area_of(if tool > 0.0 { soften(&m, tool / 2.0, 0.0) } else { m }));
            }
        }
    }
    out.pieces.push(Piece::new("penSide", plate(body, &cuts)?, vec![Place::side([0.0; 3]), Place::side([w - t, 0.0, 0.0])]));
    out.pieces.extend(parts);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    fn defaults() -> Opts {
        Opts { kind: "rack".into(), cols: 6, rows: 3, hole: 12.0, web: 6.0, h: 80.0, rise: 25.0, form: crate::boxpattern::tile("heart").unwrap(), w: 120.0, sink: 30.0, t: 4.0, front: true, motif: vec![], size: 20.0, play: 0.15, tool: 0.0 }
    }
    #[test]
    fn every_holder_goes_together() {
        for kind in ["rack", "stairs"] {
            for (cols, rows, hole, web, h, rise, t, tool, front) in [(6, 3, 12.0, 6.0, 80.0, 25.0, 4.0, 0.0, true), (1, 1, 20.0, 5.0, 60.0, 20.0, 3.0, 0.0, false), (10, 5, 18.0, 8.0, 70.0, 18.0, 6.0, 3.0, true), (4, 2, 10.0, 5.0, 45.0, 12.0, 3.0, 2.0, true), (3, 8, 12.0, 6.0, 90.0, 40.0, 4.0, 0.0, false)] {
                for motif in [vec![], circle([0.0, 0.0], 0.5)] {
                    let o = Opts { kind: kind.into(), cols, rows, hole, web, h, rise, t, tool, front, motif: motif.clone(), ..defaults() };
                    let r = pens(&o).unwrap();
                    let name = format!("{kind} {cols} × {rows} {t} {}", motif.len());
                    assert_eq!(clash(&r.pieces, t, 0.03), None, "{name}");
                    assert_eq!(r.holes, cols * rows);
                    for p in &r.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 2.4, "{name} {}: {th:?}", p.name);
                    }
                    if let Some((i, q)) = r.text {
                        assert_eq!(r.pieces[i].name, "penFront");
                        assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&r.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
                    }
                }
            }
        }
    }
    /// ein Stift, der senkrecht durch das oberste Loch steht, geht auch durch die Führung und steht auf dem Boden
    #[test]
    fn a_pen_stands_on_the_floor() {
        for kind in ["rack", "stairs"] {
            let o = Opts { kind: kind.into(), ..defaults() };
            let r = pens(&o).unwrap();
            // Mitte des Lochs in Spalte 2, Reihe 3: 4 + 6 + 6 + 18 = 34; Tiefe 4,8 + 4 + 6 + 6 + 36 = 56,8
            let (x, y) = (34.0, 56.8);
            let hit: Vec<&str> = r.pieces.iter().flat_map(|p| p.at.iter().map(move |a| (p, a))).filter(|(_, a)| a.n()[2] > 0.5).filter(|(p, a)| { let q = a.back([x, y, a.o[2]]); inside(&p.area, q[0], q[1]) }).map(|(p, _)| p.name).collect();
            assert_eq!(hit, ["penBottom"], "{kind}");
        }
    }
    /// von Hand: 6 Löcher Ø 12, Steg 6 → 72 + 42 = 114 zwischen den Seiten, 122 außen; Treppe: 80 + 2 · 25 + 6 = 136 hoch
    #[test]
    fn sizes_by_hand() {
        let r = pens(&Opts { kind: "stairs".into(), ..defaults() }).unwrap();
        assert_eq!(r.size[0], 122.0);
        assert_eq!(r.size[2], 136.0);
        assert!((r.size[1] - (8.8 + 60.0 + 1.5)).abs() < 1e-9, "{:?}", r.size);
        assert!((span(&r.pieces[0].area)[3] - 136.0).abs() < 0.01);
    }
    #[test]
    fn a_stack_is_full_of_holes() {
        for form in FORMS {
            for tool in [0.0, 3.0] {
                let o = Opts { kind: "stack".into(), form: crate::boxpattern::tile(form).unwrap(), tool, ..defaults() };
                let r = pens(&o).unwrap();
                assert!(r.holes >= if form == "tree" { 6 } else { 7 } && r.pieces[0].area.len() == 1 && r.pieces[0].area[0].len() == r.holes + 1, "{form}: {}", r.holes);
                // 30 mm tief bei 4 mm: 8 Lagen und der Boden
                assert_eq!((r.pieces[0].at.len(), r.size[2]), (8, 36.0));
                assert_eq!(clash(&r.pieces, o.t, 0.03), None, "{form}");
                assert!(thinnest(&r.pieces[0].area).is_none_or(|q| q.0 > 5.9), "{form}: {:?}", thinnest(&r.pieces[0].area));
                assert!((r.size[0].max(r.size[1]) - 120.0).abs() < 0.05, "{form}: {:?}", r.size);
            }
        }
    }
}
