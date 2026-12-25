//! LAPTOP-STÄNDER: zwei schräge Seiten mit zwei Querbrettern, oder zwei Platten, die sich kreuzen und ohne Leim zerlegen lassen.
//! Welt: vorn (Nase, davor sitzt man) ist y = 0, nach hinten steigt die Auflage an.
use crate::flatkit::{area_of, cut, material, rect, soften, tidy, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place};
use crate::polyclip::Multi;
use crate::polyoffset::offset_polygon;

pub const KINDS: [&str; 2] = ["frame", "cross"];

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
    /// Ausschnitt in den Seiten
    pub open: bool,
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
}

/// Breite der Nase und der Stege in den Seiten
fn nose(t: f64) -> f64 {
    (2.0 * t).max(10.0)
}
fn web(t: f64) -> f64 {
    (3.5 * t).max(20.0)
}
pub fn stand(o: &Opts) -> Result<Stand, String> {
    if o.kind == "cross" { cross(o) } else { frame(o) }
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
    Ok(Stand { pieces, text: Some((1, [e, 6.0, wi - e, hb - 6.0])), size: [o.w, dd - x0, h.max(out[1].max(tip[1]))] })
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
    Ok(Stand { pieces, text: None, size: [o.w + 2.0 * (n - lx) * ux, dd + (n - lx) * uy, h.max(ly)] })
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    Opts { kind: kind.into(), w: 230.0, d: 210.0, front: 40.0, tilt: 18.0, lip: 14.0, open: true, t: 5.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_stand_goes_together() {
        for kind in KINDS {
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
        for kind in KINDS {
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
}
