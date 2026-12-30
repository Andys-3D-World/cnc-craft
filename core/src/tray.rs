//! TABLETT UND SCHALE: aus einem Stück mit gefrästen Mulden oder aus Schichten geleimt (Boden und Rahmen). Rechteckig, oval oder
//! rund, mit Fächern und Griffen.
use crate::contours::{all_but, ALL};
use crate::flatkit::{area_of, circle, cut, rect, round_rect, soften, union, XY};
use crate::kit::{Piece, Place};
use crate::polyclip::{run, Multi, Op};
use crate::polyoffset::{offset_polygon, polygon_area};

pub const SHAPES: [&str; 3] = ["rect", "oval", "round"];
/// weitere Umrisse aus contours.rs
pub const MORE: [&str; ALL.len() - 6] = all_but(&["tree", "crown", "mushroom", "butterfly", "owl", "shell"]);
pub const GRIPS: [&str; 3] = ["none", "holes", "ears"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    /// außen, ohne Griff-Ohren
    pub w: f64,
    pub d: f64,
    /// Platte (gefräst: ganze Höhe), Boden unter der Mulde, Schichten im Rahmen
    pub t: f64,
    pub floor: f64,
    pub layers: usize,
    /// aus einem Stück gefräst
    pub milled: bool,
    pub rim: f64,
    pub radius: f64,
    /// Fächer nebeneinander und hintereinander, Breite der Stege dazwischen
    pub cols: usize,
    pub rows: usize,
    pub bar: f64,
    pub grip: String,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Tray {
    pub pieces: Vec<Piece>,
    /// kleinstes Fach (Breite, Tiefe) und wie viele es sind
    pub cell: XY,
    pub cells: usize,
    /// Tiefe der Mulden
    pub deep: f64,
    /// Platz für den Namen im Rahmen vorn
    pub text: [f64; 4],
    /// kein Platz im Rahmen: der Name kommt auf den Boden
    pub on_floor: bool,
    /// Griffe haben keinen Platz
    pub no_grip: bool,
}

fn oval(c: XY, a: f64, b: f64) -> Vec<XY> {
    circle([0.0, 0.0], a.max(b)).iter().map(|q| [c[0] + q[0] * a / a.max(b), c[1] + q[1] * b / a.max(b)]).collect()
}

/// Reste vom Versetzen weglassen: Punkte, die fast aufeinanderliegen, und winzige Haken zurück (die Maschine würde dort ruckeln)
fn tidy(mut p: Vec<XY>) -> Vec<XY> {
    let mut i = 0;
    while p.len() > 4 && i < p.len() {
        let n = p.len();
        let (a, b, c) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let (l, k) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
        if l < 0.05 || (u[0] * v[0] + u[1] * v[1] < 0.0 && l.min(k) < 0.3) {
            p.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    p
}

/// Platz für den Namen unten in einem gebogenen Rahmen: gerade Zeile, die ringsum im Holz bleibt. Etwa fünfmal so lang wie hoch
fn band(outer: &[XY], inner: &[XY], cx: f64, rim: f64) -> Option<[f64; 4]> {
    use crate::motifs::side;
    let low = (0..outer.len()).map(|i| (outer[i], outer[(i + 1) % outer.len()])).filter(|(a, b)| (a[0] > cx) != (b[0] > cx)).map(|(a, b)| a[1] + (b[1] - a[1]) * (cx - a[0]) / (b[0] - a[0])).fold(f64::MAX, f64::min);
    let edge = 0.12 * rim;
    let fits = |y: f64, h: f64, w: f64| {
        (-8..=8).map(|i| i as f64 / 8.0).all(|t| [[cx + w * t, y - h], [cx + w * t, y + h]].iter().all(|q| side(outer, *q, edge) == Some(true) && (inner.is_empty() || side(inner, *q, edge) == Some(false))))
    };
    let mut best: Option<(f64, [f64; 4])> = None;
    for k in 1..=16 {
        let h = 0.36 * rim * k as f64 / 16.0;
        for j in 0..=12 {
            // höher als `h` kann die Schrift nicht werden: war das schon möglich, ist nichts mehr zu gewinnen
            if best.as_ref().is_some_and(|b| h <= b.0 + 1e-6) {
                break;
            }
            let y = low + edge + h + (rim - 2.0 * edge - 2.0 * h).max(0.0) * j as f64 / 12.0;
            let (mut lo, mut hi) = (0.0, cx);
            for _ in 0..20 {
                let m = (lo + hi) / 2.0;
                if fits(y, h, m) { lo = m } else { hi = m }
            }
            let good = h.min(lo / 5.0);
            if best.as_ref().is_none_or(|b| good > b.0 + 1e-6) {
                best = Some((good, [cx - lo, y - h, cx + lo, y + h]));
            }
        }
    }
    best.map(|b| b.1)
}

pub fn tray(o: &Opts) -> Result<Tray, String> {
    let (w, d) = (o.w, if o.shape == "round" { o.w } else { o.d });
    let c = [w / 2.0, d / 2.0];
    let square = o.shape == "rect";
    let rim = o.rim.max(2.0);
    let mut out = Tray::default();
    // Griffloch 26 breit, für vier Finger bis 95 lang
    let (gw, gl) = (26.0, (d * 0.5).min(95.0));
    // Löcher im Rahmen gibt es nur beim Rechteck, sonst sind es Ohren
    let grip = match o.grip.as_str() {
        "none" => "none",
        "holes" if square => "holes",
        _ => "ears",
    };
    let side = if grip == "holes" { rim * 2.0 + gw } else { rim };
    let big = |l: Vec<Vec<XY>>| l.into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()));
    let own = crate::contours::sized(&o.shape, w, d);
    // die Ohren sitzen auf Höhe der breitesten Stelle
    let c = match &own {
        Some(r) if grip == "ears" => {
            let half = (gl / 2.0 + rim).min(d / 2.0);
            [c[0], crate::motifs::widest(r).0[1].clamp(half, d - half)]
        }
        _ => c,
    };
    let shape = |inset: f64, more: f64| -> Multi {
        if let Some(r) = &own {
            return if inset > 0.0 { big(offset_polygon(r, -inset, 0.01)).map(|p| area_of(tidy(p))).unwrap_or_default() } else { area_of(r.clone()) };
        }
        // `more` = links und rechts noch weiter hinein
        match square {
            true => area_of(round_rect(inset + more, inset, w - inset - more, d - inset, (o.radius - inset).max(o.tool / 2.0 + 0.1).max(1.0))),
            false => area_of(oval(c, w / 2.0 - inset, d / 2.0 - inset)),
        }
    };
    let mut outer = match square {
        true => area_of(round_rect(0.0, 0.0, w, d, o.radius.min(w.min(d) / 2.0))),
        false => shape(0.0, 0.0),
    };
    let mut slots: Vec<Multi> = vec![];
    let grip_ok = gl >= 60.0;
    out.no_grip = grip != "none" && !grip_ok;
    if grip != "none" && grip_ok {
        let hole = |x: f64| area_of(round_rect(x, c[1] - gl / 2.0, x + gw, c[1] + gl / 2.0, gw / 2.0 * 0.999));
        if grip == "holes" {
            slots.extend([hole(rim), hole(w - rim - gw)]);
        } else {
            // Ohr: so weit heraus, dass um das Loch überall Rand bleibt
            let far = gw + rim * 2.0 - rim.min(gw);
            let tall = gl + 2.0 * rim;
            let ear = area_of(round_rect(-far, c[1] - tall / 2.0, w + far, c[1] + tall / 2.0, (gw / 2.0 + rim).min(tall / 2.0)));
            let body = union(outer, &[ear])?;
            // der Übergang vom Ohr zur Schale ist ausgerundet: erst dicker, dann wieder dünner
            let r = (rim * 0.9).max(8.0);
            let grow = |p: &[XY], r: f64| offset_polygon(p, r, 0.01).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs()));
            outer = body.first().and_then(|p| grow(&p[0], r)).and_then(|p| grow(&p, -r)).map(|p| area_of(tidy(p))).unwrap_or(body);
            slots.extend([hole(-far + rim), hole(w + far - rim - gw)]);
        }
    }
    // --- Mulden: Innenfläche, durch Stege geteilt
    let inner = shape(rim, side - rim);
    let (x0, x1, y0, y1) = (side, w - side, rim, d - rim);
    let (nx, ny) = (o.cols.max(1), o.rows.max(1));
    let (cw, ch) = ((x1 - x0 - (nx - 1) as f64 * o.bar) / nx as f64, (y1 - y0 - (ny - 1) as f64 * o.bar) / ny as f64);
    out.cell = [cw, ch];
    let mut cells: Vec<Multi> = vec![];
    if cw > 0.0 && ch > 0.0 {
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (x0 + i as f64 * (cw + o.bar), y0 + j as f64 * (ch + o.bar));
                let m = if nx * ny == 1 { inner.clone() } else { run(Op::Intersection, &[inner.clone(), rect(x, y, x + cw, y + ch)])? };
                for p in m {
                    // Ecken so rund, wie der Fräser oder der Rahmen es vorgibt
                    let r = (o.radius - rim).max(o.tool / 2.0 + 0.1).max(3.0).min(cw.min(ch) * 0.3);
                    let s = if nx * ny == 1 { p[0].clone() } else { soften(&p[0], r, 0.0) };
                    // in einer Form wie dem Herz bleiben sonst schmale Zipfel übrig
                    let ok = own.is_none() || nx * ny == 1 || s.len() > 2 && crate::motifs::widest(&s).1 > 8.0;
                    if ok && polygon_area(&s).abs() > 60.0 {
                        cells.push(area_of(s));
                    }
                }
            }
        }
    }
    out.cells = cells.len();
    out.text = [c[0] - w * 0.3, rim * 0.18, c[0] + w * 0.3, rim * 0.82];
    if !square {
        let (a, b) = (&outer[0][0], inner.first().map(|p| &p[0]));
        let body = &a[..a.len() - 1];
        out.text = band(body, b.map_or(&[], |r| &r[..]), c[0], rim).unwrap_or([0.0; 4]);
        let small = |t: &[f64; 4]| (t[3] - t[1]).min((t[2] - t[0]) / 5.0) < 2.4;
        if small(&out.text) && !o.milled {
            let big = cells.iter().max_by(|a, b| polygon_area(&a[0][0]).abs().total_cmp(&polygon_area(&b[0][0]).abs()));
            if let Some(f) = big.and_then(|m| crate::contours::field(&m[0][0][..m[0][0].len() - 1], 3.0, 6.0)) {
                (out.text, out.on_floor) = (f, true);
            }
        }
    }
    if o.milled {
        out.deep = (o.t - o.floor).max(0.0);
        let area = cut(outer, &slots)?;
        out.pieces.push(Piece { pocket: cells.concat(), ..Piece::new("trayBody", area, vec![Place::flat([0.0; 3])]) });
    } else {
        out.deep = o.layers.max(1) as f64 * o.t;
        let floor = cut(outer, &slots)?;
        let ring = cut(floor.clone(), &cells)?;
        out.pieces.push(Piece::new("trayFloor", floor, vec![Place::flat([0.0; 3])]));
        out.pieces.push(Piece::new("trayRing", ring, (1..=o.layers.max(1)).map(|k| Place::flat([0.0, 0.0, k as f64 * o.t])).collect()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, span, thinnest};
    use crate::kit::{clash, inside};

    fn opts() -> Opts {
        Opts { shape: "rect".into(), w: 360.0, d: 240.0, t: 6.0, floor: 6.0, layers: 3, milled: false, rim: 14.0, radius: 24.0, cols: 1, rows: 1, bar: 10.0, grip: "holes".into(), tool: 0.0 }
    }
    /// the place for the name lies on wood all around, and it is not a speck
    fn name_on_wood(l: &Tray) -> bool {
        let p = if l.on_floor { &l.pieces[0] } else { l.pieces.last().unwrap() };
        let t = l.text;
        let on = |x: f64, y: f64| inside(&p.area, x, y) && !p.pocket.iter().any(|q| inside(&vec![q.clone()], x, y));
        (0..=20).map(|i| i as f64 / 20.0).all(|u| [t[1], t[3]].iter().all(|y| on(t[0] + (t[2] - t[0]) * u, *y)))
    }
    #[test]
    fn every_tray_keeps_its_rim() {
        for shape in SHAPES {
            for grip in GRIPS {
                for (cols, rows) in [(1, 1), (2, 1), (3, 2), (4, 1)] {
                    for (w, d, milled, tool, t) in [(360.0, 240.0, false, 0.0, 6.0), (300.0, 200.0, true, 6.0, 24.0), (240.0, 130.0, true, 8.0, 18.0)] {
                        let o = Opts { shape: shape.into(), grip: grip.into(), cols, rows, w, d, milled, tool, t, ..opts() };
                        let name = format!("{shape} {grip} {cols}x{rows} {w} {milled}");
                        let l = tray(&o).unwrap();
                        assert!(!l.no_grip, "{name}");
                        assert!(name_on_wood(&l) && l.text[3] - l.text[1] > 4.0, "{name} {:?}", l.text);
                        // bei Rundem fallen winzige Fächer in den Ecken weg, sonst sind alle da
                        assert!(if shape == "rect" { l.cells == cols * rows } else { l.cells >= cols.max(rows) && l.cells <= cols * rows }, "{name} {}", l.cells);
                        for p in &l.pieces {
                            assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                            let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                            assert!(th.0 > 9.0, "{name} {} {th:?}", p.name);
                            assert!(p.pocket.iter().flatten().flatten().all(|q| inside(&p.area, q[0], q[1])), "{name}");
                        }
                        // auch um die gefrästen Mulden bleibt der Rand stehen
                        let b = l.pieces.last().unwrap();
                        if milled {
                            let rest = cut(b.area.clone(), &[b.pocket.clone()]).unwrap();
                            assert!(rest.len() == 1 && thinnest(&rest).unwrap().0 > 9.0, "{name} {:?}", thinnest(&rest));
                        }
                        assert_eq!(clash(&l.pieces, t, 0.03), None, "{name}");
                    }
                }
            }
        }
    }
    /// von Hand: Rechteck 360 × 240, Rand 14, Griffe 14 + 26 + 14 = 54 je Seite, drei Fächer mit 10er Stegen
    #[test]
    fn sizes_by_hand() {
        let l = tray(&Opts { cols: 3, ..opts() }).unwrap();
        assert!((l.cell[0] - (360.0 - 108.0 - 20.0) / 3.0).abs() < 1e-9 && (l.cell[1] - 212.0).abs() < 1e-9);
        assert_eq!((l.deep, l.pieces[1].at.len()), (18.0, 3));
        let l = tray(&Opts { grip: "none".into(), milled: true, t: 20.0, radius: 0.0, ..opts() }).unwrap();
        assert_eq!((l.deep, span(&l.pieces[0].pocket)), (14.0, [14.0, 14.0, 346.0, 226.0]));
        assert!((material(&l.pieces[0].area) - 360.0 * 240.0).abs() < 1e-6);
        assert!(tray(&Opts { d: 90.0, ..opts() }).unwrap().no_grip);
    }
    #[test]
    fn every_other_shape_keeps_its_rim_too() {
        for shape in MORE {
            for (cols, rows) in [(1, 1), (2, 1), (3, 2)] {
                for (grip, milled, tool, t) in [("none", false, 0.0, 6.0), ("ears", false, 0.0, 6.0), ("holes", true, 6.0, 24.0)] {
                    let o = Opts { shape: shape.into(), grip: grip.into(), cols, rows, w: 340.0, d: 300.0, milled, tool, t, ..opts() };
                    let name = format!("{shape} {grip} {cols}x{rows}");
                    let l = tray(&o).unwrap();
                    assert!(l.cells >= cols.max(rows) && l.cells <= cols * rows, "{name} {}", l.cells);
                    for p in &l.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 7.0, "{name} {} {th:?}", p.name);
                        assert!(p.pocket.iter().flatten().flatten().all(|q| inside(&p.area, q[0], q[1])), "{name}");
                    }
                    let b = l.pieces.last().unwrap();
                    if milled {
                        let rest = cut(b.area.clone(), &[b.pocket.clone()]).unwrap();
                        assert!(rest.len() == 1 && thinnest(&rest).unwrap().0 > 7.0, "{name} {:?}", thinnest(&rest));
                    }
                    assert!(name_on_wood(&l), "{name} {:?} {}", l.text, l.on_floor);
                    if grip == "none" {
                        let b = span(&l.pieces[0].area);
                        assert!(b.iter().zip([0.0, 0.0, 340.0, 300.0]).all(|(a, w)| (a - w).abs() < 0.05), "{name} {b:?}");
                    }
                    assert_eq!(clash(&l.pieces, t, 0.03), None, "{name}");
                }
            }
        }
    }
}
