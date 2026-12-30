//! TEELICHTHALTER in drei Arten: `stack` = eine Form aus aufeinander geleimten Lagen, `row` = flache Kiste mit mehreren Lichtern in einer
//! Reihe, `screen` = Platte mit Motiven, das Licht steht dahinter. Welt wie in kit.rs, unten ist z = 0.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, round_rect, soften, XY};
use crate::kit::{closed_box, mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::motifs::{bounds, gap, panel, put, scatter, widest};
use crate::polyclip::Multi;


/// Umrisse der Schale aus Lagen: eigene aus boxpattern.rs, dahinter die aus contours.rs
pub const FORMS: [&str; ALL.len() + 1] = join(&["circle", "hex", "moon"], &["hexagon", "butterfly"]);

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// stack: Umriss (beliebige Größe); seine größere Seite wird `w`
    pub form: Vec<XY>,
    /// Breite, Tiefe, bei `screen` die Höhe der Platte
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub top: String,
    pub t: f64,
    /// Lichter, Durchmesser des Lochs, so tief sitzt das Licht
    pub n: usize,
    pub hole: f64,
    pub sink: f64,
    /// screen: Formen (Ø 1), Größe, Steg, eine große in der Mitte, auch hinten eine Platte
    pub tiles: Vec<Vec<XY>>,
    pub size: f64,
    pub web: f64,
    pub big: bool,
    pub both: bool,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Light {
    pub pieces: Vec<Piece>,
    /// dünnste Stelle zwischen Lichtloch und Rand
    pub wall: f64,
    /// stack: Lagen; screen: Zahl der Formen je Platte
    pub count: usize,
    pub tall: f64,
    /// Felder zum Gravieren: Teil und Rechteck. `text` = Name, `between` = zwischen den Lichtern, `front` = vor jedem Licht
    pub text: Option<(usize, [f64; 4])>,
    pub between: Vec<(usize, [f64; 4])>,
    pub front: Vec<(usize, [f64; 4])>,
}

pub fn light(o: &Opts) -> Result<Light, String> {
    match o.kind.as_str() {
        "row" => row(o),
        "screen" => screen(o),
        _ => stack(o),
    }
}
/// Lagen gleicher Form, alle bis auf die unterste mit Loch an der breitesten Stelle
fn stack(o: &Opts) -> Result<Light, String> {
    // in die Mitte und so groß wie gewünscht
    let sized = |f: &[XY]| {
        let b = bounds(f);
        let k = o.w / (b[2] - b[0]).max(b[3] - b[1]);
        put(f, [-(b[0] + b[2]) / 2.0 * k, -(b[1] + b[3]) / 2.0 * k], k, 0.0)
    };
    // Spitzen werden etwas rund (sie brechen sonst ab), innere Ecken so weit, wie der Fräser kommt
    let form = sized(&soften(&sized(&o.form), 1.5, (o.tool / 2.0).max(0.5)));
    let (c, r) = widest(&form);
    let rings = ((o.sink / o.t - 0.05).ceil() as usize).max(1);
    let open = plate(area_of(form.clone()), &[area_of(circle(c, o.hole / 2.0))])?;
    let t = o.t;
    Ok(Light {
        pieces: vec![
            Piece::new("teaRing", open, (0..rings).map(|i| Place::flat([0.0, 0.0, (i + 1) as f64 * t])).collect()),
            Piece::new("teaFloor", area_of(form), vec![Place::flat([0.0; 3])]),
        ],
        wall: r - o.hole / 2.0,
        count: rings + 1,
        tall: (rings + 1) as f64 * t,
        ..Default::default()
    })
}
/// Mitten der Lichter auf der Länge `w`: gleich verteilt, an den Enden halb so viel Platz
fn spots(o: &Opts, w: f64) -> Vec<f64> {
    let n = o.n.max(1);
    (0..n).map(|i| w * (i as f64 + 0.5) / n as f64).collect()
}
fn row(o: &Opts) -> Result<Light, String> {
    let (w, d, t) = (o.w, o.d, o.t);
    // das Licht steht auf dem Boden der Kiste, `sink` ab der Oberseite
    let h = o.sink + t;
    let faces = closed_box(w, d, h, t, (2.5 * t).max(12.0), o.play, o.tool)?;
    let at = spots(o, w);
    let mut out = Light { tall: h, count: 6, ..Default::default() };
    out.wall = (d - o.hole) / 2.0 - t;
    out.wall = out.wall.min(at[0] - o.hole / 2.0 - t);
    if o.n > 1 {
        out.wall = out.wall.min(at[1] - at[0] - o.hole);
    }
    for (i, (area, _, place)) in faces.into_iter().enumerate() {
        let (name, area) = match i {
            4 => ("teaTop", plate(area, &at.iter().map(|x| area_of(circle([*x, d / 2.0], o.hole / 2.0))).collect::<Vec<_>>())?),
            5 => ("teaFloor", area),
            _ => ("teaSide", area),
        };
        out.pieces.push(Piece::new(name, area, vec![place]));
    }
    // Felder: vorn der Name, oben zwischen und vor den Lichtern
    let m = 2.5;
    if h - 2.0 * (t + m) > 4.0 {
        out.text = Some((0, [2.0 * t + m, t + m, w - 2.0 * t - m, h - t - m]));
    }
    for q in at.windows(2) {
        let (c, s) = ((q[0] + q[1]) / 2.0, (q[1] - q[0] - o.hole - 8.0).min(d - 2.0 * (t + 4.0)));
        if s > 6.0 {
            out.between.push((4, [c - s / 2.0, (d - s) / 2.0, c + s / 2.0, (d + s) / 2.0]));
        }
    }
    let (y0, y1) = (t + m, (d - o.hole) / 2.0 - m);
    if y1 - y0 > 4.0 {
        out.front = at.iter().map(|x| (4, [x - o.hole / 2.0, y0, x + o.hole / 2.0, y1])).collect();
    }
    Ok(out)
}
fn screen(o: &Opts) -> Result<Light, String> {
    let (w, d, t) = (o.w, o.d, o.t);
    let e = (1.5 * t).max(6.0);
    let pw = w - 2.0 * e;
    let ring = panel(&o.top, pw, o.h);
    let mut out = Light { tall: o.h + 2.0 * t, ..Default::default() };
    // Motive: die große an der breitesten Stelle, die kleinen im Raster darum
    let margin = (2.0 * t).max(6.0);
    let (c, r) = widest(&ring);
    let mut cuts: Vec<Vec<XY>> = vec![];
    let mut keep = vec![];
    if o.big && !o.tiles.is_empty() {
        let b = ((r - margin) * if o.size > 0.0 { 0.7 } else { 1.0 }).max(0.0);
        if b >= 10.0 {
            cuts.push(put(&o.tiles[0], c, 2.0 * b, 0.0));
            keep.push((c, b));
        }
    }
    cuts.extend(scatter(&ring, c[1], margin, o.size, o.web, &o.tiles, &keep));
    out.count = cuts.len();
    let cuts: Vec<Multi> = cuts.into_iter().map(|q| area_of(if o.tool > 0.0 { soften(&q, o.tool / 2.0, 0.0) } else { q })).collect();
    let at = tabs(pw, 70.0, t);
    let area = plate(with_tenons(area_of(ring), &tenons([-pw / 2.0, 0.0], [pw / 2.0, 0.0], &at, t), o.tool)?, &cuts)?;
    // Platten vorn und, wenn gewünscht, hinten; dazwischen die Lichter
    let mut ys = vec![e + t / 2.0];
    if o.both {
        ys.push(d - e - t / 2.0);
    }
    let y = (e + t + if o.both { d - e - t } else { d - 2.0 }) / 2.0;
    let xs = spots(o, pw);
    let mut holes: Vec<Multi> = xs.iter().map(|x| area_of(circle([e + x, y], o.hole / 2.0))).collect();
    for q in &ys {
        holes.extend(mortises([e, *q], false, &at, t, o.play, o.tool));
    }
    let base = round_rect(0.0, 0.0, w, d, (0.12 * d).max(4.0));
    out.wall = xs.iter().map(|x| gap(&base, [e + x, y])).fold(f64::MAX, f64::min) - o.hole / 2.0;
    out.wall = out.wall.min(y - e - t - o.hole / 2.0);
    if o.n > 1 {
        out.wall = out.wall.min(xs[1] - xs[0] - o.hole);
    }
    out.pieces.push(Piece::new("teaPanel", area, ys.iter().map(|q| Place::front([w / 2.0, q + t / 2.0, 2.0 * t])).collect()));
    out.pieces.push(Piece::new("teaTop", plate(area_of(base.clone()), &holes)?, vec![Place::flat([0.0, 0.0, t])]));
    out.pieces.push(Piece::new("teaFloor", area_of(base), vec![Place::flat([0.0; 3])]));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::clash;
    use crate::motifs::TOPS;

    fn defaults(kind: &str) -> Opts {
        let o = Opts { kind: kind.into(), form: crate::boxpattern::tile("heart").unwrap(), w: 110.0, d: 90.0, h: 170.0, top: "arch".into(), t: 4.0, n: 1, hole: 40.0, sink: 15.0, tiles: vec![circle([0.0, 0.0], 0.5)], size: 12.0, web: 4.0, big: true, both: false, play: 0.1, tool: 0.0 };
        match kind {
            "row" => Opts { w: 320.0, n: 4, sink: 24.0, ..o },
            "screen" => Opts { w: 150.0, ..o },
            _ => o,
        }
    }
    fn check(name: &str, l: &Light, t: f64) {
        assert_eq!(clash(&l.pieces, t, 0.03), None, "{name}");
        for p in &l.pieces {
            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
            let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
            // Herz und Blatt haben von sich aus Spitzen, die in das Loch zeigen
            assert!(th.0 > 2.9 || (p.name == "teaPanel" && !name.contains("circle")), "{name} {}: {th:?}", p.name);
        }
    }
    #[test]
    fn every_stack_holds_its_light() {
        for form in FORMS {
            for (t, tool) in [(4.0, 0.0), (6.0, 6.0)] {
                let o = Opts { form: crate::boxpattern::tile(form).unwrap(), w: 200.0, t, tool, ..defaults("stack") };
                let l = light(&o).unwrap();
                check(form, &l, t);
                assert!(l.wall > 3.0, "{form}: {}", l.wall);
                let b = span(&l.pieces[1].area);
                assert!(((b[2] - b[0]).max(b[3] - b[1]) - 200.0).abs() < 1e-6, "{form}: {b:?}");
            }
        }
        // von Hand: 15 tief aus 4 mm = vier Lagen mit Loch und der Boden, 20 hoch
        let l = light(&defaults("stack")).unwrap();
        assert_eq!((l.count, l.tall, l.pieces[0].at.len()), (5, 20.0, 4));
        // 15 tief aus 3 mm: genau fünf Lagen, nicht sechs
        assert_eq!(light(&Opts { t: 3.0, ..defaults("stack") }).unwrap().count, 6);
    }
    /// von Hand: 320 lang, vier Lichter: Mitten bei 40, 120, 200, 280; zwischen zwei Löchern 40, zum Rand 90/2 − 20 − 4 = 21,
    /// am Ende 40 − 20 − 4 = 16
    #[test]
    fn a_row_of_four() {
        for (t, tool) in [(4.0, 0.0), (6.0, 3.0), (3.0, 0.0)] {
            let l = light(&Opts { t, tool, ..defaults("row") }).unwrap();
            check(&format!("row {t}"), &l, t);
        }
        let l = light(&defaults("row")).unwrap();
        assert_eq!((l.tall, l.wall, l.between.len(), l.front.len()), (28.0, 16.0, 3, 4));
        assert_eq!(l.between[0].1, [64.0, 29.0, 96.0, 61.0]);
        assert!(l.text.is_some_and(|q| q.1[3] - q.1[1] > 14.0));
    }
    #[test]
    fn every_screen_stands() {
        for top in TOPS {
            for tiles in [vec!["circle"], vec!["heart"], vec!["star", "tree"], vec!["snowflake"]] {
                for (w, h, both, n, t, tool) in [(150.0, 170.0, false, 1, 4.0, 0.0), (300.0, 160.0, true, 3, 4.0, 0.0), (220.0, 260.0, true, 2, 6.0, 3.0)] {
                    let o = Opts { w, h, both, n, t, tool, top: top.into(), d: 100.0, tiles: tiles.iter().map(|q| crate::boxpattern::tile(q).unwrap()).collect(), size: 18.0, web: 6.0, ..defaults("screen") };
                    let l = light(&o).unwrap();
                    check(&format!("{top} {tiles:?} {w}"), &l, t);
                    assert!(l.count > 4 && l.wall > 3.0, "{top} {tiles:?} {w}: {} {}", l.count, l.wall);
                    assert_eq!(l.pieces[0].at.len(), 1 + usize::from(both));
                    assert!((span(&l.pieces[0].area)[3] - h).abs() < 0.01);
                }
            }
        }
    }
}
