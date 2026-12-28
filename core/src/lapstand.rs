//! LAPTOP-STÄNDER: zwei schräge Seiten mit zwei Querbrettern, oder zwei Platten, die sich kreuzen und ohne Leim zerlegen lassen.
//! `riser` ist ein gerades Podest für den Bildschirm mit Fächern darunter.
//! Welt: vorn (Nase, davor sitzt man) ist y = 0, nach hinten steigt die Auflage an.
use crate::flatkit::{area_of, cut, material, rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;
use crate::polyoffset::offset_polygon;

pub const KINDS: [&str; 3] = ["frame", "cross", "riser"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Breite über alles, Länge der schrägen Auflage
    pub w: f64,
    pub d: f64,
    /// Höhe der Auflage vorn, Neigung in Grad
    pub front: f64,
    pub tilt: f64,
    /// so weit steht die Nase vorn über die Auflage
    pub lip: f64,
    /// Ausschnitt in den Seiten; beim Podest bleibt unter der Rückwand Platz für Kabel
    pub open: bool,
    /// Fächer unter dem Podest
    pub cells: usize,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Stand {
    pub pieces: Vec<Piece>,
    /// Teil und Feld für den Text (nur bei `frame`: auf dem hinteren Brett, von hinten zu lesen)
    pub text: Option<(usize, [f64; 4])>,
    pub size: [f64; 3],
    /// freie Weite zwischen zwei Stützen (nur Podest)
    pub free: f64,
}

/// Breite der Nase und der Stege in den Seiten
fn nose(t: f64) -> f64 {
    (2.0 * t).max(10.0)
}
fn web(t: f64) -> f64 {
    (3.5 * t).max(20.0)
}
pub fn stand(o: &Opts) -> Result<Stand, String> {
    match o.kind.as_str() {
        "cross" => cross(o),
        "riser" => riser(o),
        _ => frame(o),
    }
}

fn frame(o: &Opts) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let (s, c) = o.tilt.to_radians().sin_cos();
    let (n, wb) = (nose(t), web(t));
    // Seite von rechts: x nach hinten, y nach oben. Die Nase steht senkrecht auf der Auflage
    let (dd, h) = (o.d * c, o.front + o.d * s);
    let (tip, out) = ([-o.lip * s, o.front + o.lip * c], [-o.lip * s - n * c, o.front + o.lip * c - n * s]);
    let x0 = out[0];
    let ring = tidy(soften(&[[x0, 0.0], [dd, 0.0], [dd, h], [0.0, o.front], tip, out], 4.0, 1.0));
    let edge = |x: f64| o.front + x * s / c;
    // Querbretter mitten in den Stegen vorn und hinten, 8 mm über dem Boden
    let (xf, xb, y0) = (x0 + wb / 2.0, dd - wb / 2.0, 8.0);
    let skin = (1.6 * t).max(8.0);
    let hf = (edge((xf - t).max(0.0)) - skin - y0).min(60.0);
    let hb = (edge(xb - t) - skin - y0).min((0.62 * h).max(40.0));
    let wi = o.w - 2.0 * t;
    if hf < (2.0 * t).max(12.0) || hb < (2.0 * t).max(12.0) || xb - xf < 3.0 * t || wi < 60.0 {
        return Err("small".into());
    }
    let (tf, tb) = (tabs(hf, 60.0, t), tabs(hb, 60.0, t));
    let mut holes = mortises([xf, y0], true, &tf, t, o.play, tool);
    holes.extend(mortises([xb, y0], true, &tb, t, o.play, tool));
    if o.open {
        // Loch mit gleich breiten Stegen ringsum; ein winziges lohnt sich nicht
        let hull = [[x0, 0.0], [dd, 0.0], [dd, h], [0.0, o.front], [x0, o.front]];
        let size = |q: &[XY]| material(&area_of(q.to_vec()));
        if let Some(q) = offset_polygon(&hull, -wb, 0.01).into_iter().max_by(|a, b| size(a).total_cmp(&size(b))) {
            let q = tidy(soften(&q, 6.0f64.max(tool / 2.0), 0.0));
            if q.len() > 2 && size(&q) > 500.0 {
                holes.push(area_of(q));
            }
        }
    }
    let side = plate(area_of(ring), &holes)?;
    let rail = |h: f64, at: &[XY]| -> Result<Multi, String> {
        let mut q = tenons([wi, 0.0], [wi, h], at, t);
        q.extend(tenons([0.0, h], [0.0, 0.0], &at.iter().map(|q| [h - q[1], h - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(rect(0.0, 0.0, wi, h), &q, tool)
    };
    let pieces = vec![
        Piece::new("lapSide", side, vec![Place::side([0.0, 0.0, 0.0]), Place::side([o.w - t, 0.0, 0.0])]),
        // hinten zu lesen
        Piece::new("lapBack", rail(hb, &tb)?, vec![Place { o: [o.w - t, xb - t / 2.0, y0], u: [-1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0] }]),
        Piece::new("lapFront", rail(hf, &tf)?, vec![Place::front([t, xf + t / 2.0, y0])]),
    ];
    let e = 8.0;
    Ok(Stand { pieces, text: Some((1, [e, 6.0, wi - e, hb - 6.0])), size: [o.w, dd - x0, h.max(out[1].max(tip[1]))], free: 0.0 })
}

fn cross(o: &Opts) -> Result<Stand, String> {
    let (t, tool) = (o.t, o.tool);
    let (s, c) = o.tilt.to_radians().sin_cos();
    let (dd, n) = (o.d * c, nose(t));
    // Platte über die Ecken: k = Länge auf dem Boden, s läuft von vorn nach hinten
    let k = o.w.hypot(dd);
    let rise = dd * s / c / k;
    let top = |x: f64| o.front + x * rise;
    let (h, mid) = (top(k), top(k / 2.0));
    let wb = (7.0 * t).max(38.0);
    // die Nase lehnt so, dass die Vorderkante des Laptops glatt anliegt
    let lean = s / c * k / dd;
    let (lx, ly) = (-o.lip * c * lean, o.front + o.lip * c);
    let foot = 26.0f64.max(4.0 * t);
    if mid < 30.0 || k < 4.0 * foot {
        return Err("small".into());
    }
    // Bogen unten: unter der Auflage bleibt überall gleich viel stehen
    let under = |x: f64| (top(x) - wb).max(0.0);
    let mut ring: Vec<XY> = vec![[lx - n, 0.0]];
    if o.open && under(k - foot) > 8.0 {
        let a = if under(foot) > 0.0 { foot } else { ((wb - o.front) / rise).clamp(foot, k - foot) };
        ring.extend([[a, 0.0], [a, under(a)], [k - foot, under(k - foot)], [k - foot, 0.0]]);
    }
    ring.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    ring.extend([[k, 0.0], [k, h], [0.0, o.front], [lx, ly], [lx - n, ly]]);
    let solid = tidy(soften(&ring, 3.0, 10.0f64.max(tool / 2.0)));
    // die Ecke zwischen Auflage und Nase bleibt scharf, sonst liegt der Laptop auf der Rundung
    let solid = cut(area_of(solid), &[area_of(vec![[0.0, o.front], [12.0, top(12.0)], [lx + 12.0, ly + 12.0 * rise], [lx, ly]])])?;
    // Schlitz: so breit, dass die schräg kreuzende Platte hineinpasst
    let th = 2.0 * dd.atan2(o.w);
    let gap = t * (1.0 + th.cos().abs()) / th.sin() + o.play;
    let low = if o.open && under(k - foot) > 8.0 { under(k / 2.0) } else { 0.0 };
    let half = (mid + low) / 2.0;
    if mid - low < 20.0 {
        return Err("small".into());
    }
    let (a, b) = (k / 2.0 - gap / 2.0, k / 2.0 + gap / 2.0);
    let upper = cut(solid.clone(), &[area_of(crate::flatkit::slot(a, half - o.play / 2.0, b, mid + 40.0, tool, [true, true, false, false]))])?;
    let lower = cut(solid, &[area_of(crate::flatkit::slot(a, low - 5.0, b, half + o.play / 2.0, tool, [false, false, true, true]))])?;
    let (ux, uy) = (o.w / k, dd / k);
    let (na, nb) = ([uy, -ux], [uy, ux]);
    let pieces = vec![
        Piece::new("lapCross", upper, vec![Place { o: [-na[0] * t / 2.0, -na[1] * t / 2.0, 0.0], u: [ux, uy, 0.0], v: [0.0, 0.0, 1.0] }]),
        Piece::new("lapCross", lower, vec![Place { o: [o.w - nb[0] * t / 2.0, -nb[1] * t / 2.0, 0.0], u: [-ux, uy, 0.0], v: [0.0, 0.0, 1.0] }]),
    ];
    Ok(Stand { pieces, text: None, size: [o.w + 2.0 * (n - lx) * ux, dd + (n - lx) * uy, h.max(ly)], free: 0.0 })
}
/// Podest: oben ein Brett w × d, darunter Seiten, Zwischenwände und eine Rückwand; alle Zapfen gehen nach oben ins Brett
fn riser(o: &Opts) -> Result<Stand, String> {
    let (t, tool, w, d) = (o.t, o.tool, o.w, o.d);
    let cells = o.cells.clamp(1, 6);
    let hi = o.front - t;
    // Rand des Bretts neben den Seiten; hinten steht die Rückwand noch einmal so weit davor
    let e = (1.2 * t).max(8.0);
    let (y0, y1) = (e, d - e);
    let yb = y1 - (1.2 * t).max(6.0);
    let wi = w - 2.0 * (e + t);
    let hb = if o.open { (0.6 * hi).max(3.0 * t) } else { hi };
    let free = (wi - (cells - 1) as f64 * t) / cells as f64;
    // vorn auf dem Brett bleibt ein Streifen ohne Zapfen für einen Text
    let strip = (0.18 * d).clamp(16.0, 45.0);
    let (zb, front) = (hi - hb, strip - y0 + 4.0);
    if hi < 4.0 * t.max(5.0) || free < 40.0 || yb - y0 - front < 6.0 * t || hb > hi {
        return Err("small".into());
    }
    let shift = |q: Vec<XY>, d: f64| q.iter().map(|q| [q[0] + d, q[1] + d]).collect::<Vec<_>>();
    let back = |q: &[XY], l: f64| q.iter().map(|q| [l - q[1], l - q[0]]).collect::<Vec<_>>();
    // Zapfen: Seiten und Zwischenwände oben, Rückwand an den Seiten, Rückwand oben je Fach
    let (ls, ld) = (y1 - y0, yb - t - y0);
    let (ts, td, tb) = (shift(tabs(ld - front, 70.0, t), front), shift(tabs(ld - front - t, 70.0, t), front), tabs(hb, 60.0, t));
    let xs: Vec<f64> = (0..=cells).map(|k| e + k as f64 * (free + t)).collect();
    let tw: Vec<XY> = (0..cells).flat_map(|k| shift(tabs(free, 90.0, t), k as f64 * (free + t))).collect();
    let mut side_tabs = tenons([ls, hi], [0.0, hi], &back(&ts, ls), t);
    side_tabs.truncate(ts.len());
    let side = plate(with_tenons(rect(0.0, 0.0, ls, hi), &side_tabs, tool)?, &mortises([ld + t / 2.0, zb], true, &tb, t, o.play, tool))?;
    let mut e1 = tenons([ld, hi], [0.0, hi], &back(&td, ld), t);
    e1.extend(tenons([ld, zb], [ld, hi], &tb, t));
    let inner = with_tenons(rect(0.0, 0.0, ld, hi), &e1, tool)?;
    let mut e2 = tenons([wi, 0.0], [wi, hb], &tb, t);
    e2.extend(tenons([wi, hb], [0.0, hb], &back(&tw, wi), t));
    e2.extend(tenons([0.0, hb], [0.0, 0.0], &back(&tb, hb), t));
    let mut cuts: Vec<Multi> = vec![];
    let mut top: Vec<Multi> = mortises([e + t, yb - t / 2.0], false, &tw, t, o.play, tool);
    for (k, x) in xs.iter().enumerate() {
        let outer = k == 0 || k == cells;
        top.extend(mortises([x + t / 2.0, y0], true, if outer { &ts } else { &td }, t, o.play, tool));
        if !outer {
            cuts.extend(mortises([x - e - t / 2.0, 0.0], true, &tb, t, o.play, tool));
        }
    }
    let rear = plate(with_tenons(rect(0.0, 0.0, wi, hb), &e2, tool)?, &cuts)?;
    let board = plate(area_of(crate::flatkit::round_rect(0.0, 0.0, w, d, 8.0)), &top)?;
    let mut pieces = vec![
        Piece::new("riserTop", board, vec![Place::flat([0.0, 0.0, hi])]),
        Piece::new("riserSide", side, [xs[0], xs[cells]].map(|x| Place::side([x, y0, 0.0])).to_vec()),
        Piece::new("riserBack", rear, vec![Place::front([e + t, yb, zb])]),
    ];
    if cells > 1 {
        pieces.push(Piece::new("riserWall", inner, xs[1..cells].iter().map(|x| Place::side([*x, y0, 0.0])).collect()));
    }
    Ok(Stand { pieces, text: Some((0, [e, 6.0, w - e, strip - 2.0])), size: [w, d, o.front], free })
}
/// ab dieser freien Weite biegt sich das Brett sichtbar durch: Bei einem Bildschirm mit 5 kg sind es dann etwa 1 mm
pub fn sag(t: f64) -> f64 {
    45.0 * t
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    Opts { kind: kind.into(), w: 230.0, d: 210.0, front: 40.0, tilt: 18.0, lip: 14.0, open: true, cells: 2, t: 5.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_stand_goes_together() {
        for kind in ["frame", "cross"] {
            for (w, d, front, tilt, open, t, tool) in [(230.0, 210.0, 40.0, 18.0, true, 5.0, 0.0), (200.0, 180.0, 60.0, 8.0, true, 3.0, 0.0), (260.0, 240.0, 50.0, 30.0, true, 9.0, 6.0), (280.0, 200.0, 45.0, 12.0, false, 6.0, 3.0)] {
                let o = Opts { w, d, front, tilt, open, t, tool, ..defaults(kind) };
                let s = stand(&o).unwrap();
                let name = format!("{kind} {t}");
                assert_eq!(clash(&s.pieces, t, 0.03), None, "{name}");
                for p in &s.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 2.9, "{name} {}: {th:?}", p.name);
                }
                if let Some((i, q)) = s.text {
                    assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&s.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
                }
                assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), if kind == "cross" { 2 } else { 4 });
            }
        }
        assert!(stand(&Opts { front: 10.0, ..defaults("frame") }).is_err());
    }
    /// von Hand: 200 lang bei 30° sind 100 höher; die Auflage beider Bauarten liegt auf derselben Ebene
    #[test]
    fn a_stand_by_hand() {
        for kind in ["frame", "cross"] {
            let o = Opts { d: 200.0, tilt: 30.0, front: 50.0, w: 220.0, ..defaults(kind) };
            let s = stand(&o).unwrap();
            assert!((s.size[2] - 150.0).abs() < 1e-9, "{kind}");
            for p in &s.pieces {
                for a in p.at.iter().filter(|_| p.name != "lapFront" && p.name != "lapBack") {
                    // in der Mitte der Auflage: knapp darunter ist Holz, knapp darüber nicht
                    let b = span(&p.area);
                    for x in [0.2, 0.35, 0.65, 0.8].map(|q| q * b[2]) {
                        let top = (0..4000).map(|i| i as f64 * 0.05).filter(|y| inside(&p.area, x, *y)).fold(0.0, f64::max);
                        let w = a.at(x, top, o.t / 2.0);
                        assert!((w[2] - 50.0 - w[1] * 30f64.to_radians().tan()).abs() < 0.12, "{kind} {x}: {w:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn every_riser_goes_together() {
        for (w, d, front, cells, open, t, tool) in [(460.0, 220.0, 100.0, 2, true, 5.0, 0.0), (300.0, 160.0, 60.0, 1, false, 3.0, 0.0), (900.0, 280.0, 140.0, 5, true, 12.0, 6.0), (600.0, 240.0, 90.0, 4, false, 9.0, 3.0)] {
            let o = Opts { w, d, front, cells, open, t, tool, ..defaults("riser") };
            let s = stand(&o).unwrap();
            assert_eq!(clash(&s.pieces, t, 0.03), None, "{cells} {t}");
            for p in &s.pieces {
                assert_eq!(p.area.len(), 1, "{cells} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                assert!(th.0 > 2.9, "{cells} {t} {}: {th:?}", p.name);
            }
            let (i, q) = s.text.unwrap();
            // im Feld für den Text ist kein Zapfen
            let n = 40;
            assert!((0..=n).flat_map(|x| [q[1], (q[1] + q[3]) / 2.0, q[3]].map(|y| (x, y))).all(|(x, y)| inside(&s.pieces[i].area, q[0] + (q[2] - q[0]) * x as f64 / n as f64, y)), "{cells}");
            assert_eq!(s.pieces.iter().map(|p| p.at.len()).sum::<usize>(), 3 + cells);
        }
        assert!(stand(&Opts { front: 25.0, t: 9.0, ..defaults("riser") }).is_err());
        assert!(stand(&Opts { w: 150.0, cells: 4, ..defaults("riser") }).is_err());
        // von Hand: 460 − 2 · 8 Rand − 2 · 5 Seiten = 434, abzüglich einer Wand geteilt durch 2
        assert!((stand(&Opts { w: 460.0, ..defaults("riser") }).unwrap().free - 214.5).abs() < 1e-9);
    }
    /// von Hand: Balken auf zwei Stützen, Kraft F in der Mitte: F · L³ / (48 · E · I). 50 N, Tiefe 220, Sperrholz mit E = 4000
    #[test]
    fn the_board_sags_about_a_millimetre_at_the_limit() {
        for t in [5.0f64, 9.0, 15.0] {
            let i = 220.0 * t.powi(3) / 12.0;
            let f = 50.0 * sag(t).powi(3) / (48.0 * 4000.0 * i);
            assert!(f > 0.9 && f < 1.5, "{t}: {f}");
        }
    }
}
