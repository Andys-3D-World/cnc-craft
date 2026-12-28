//! BÜCHER-ABLAGEN für den Tisch: `trough` = zwei Bretter über Eck, schräg in zwei Seiten – die Bücher lehnen sich von selbst an;
//! `row` = Boden, zwei Seiten und eine Leiste hinten. Welt: x nach rechts, y nach hinten, z nach oben.
use crate::flatkit::{area_of, slot, soften, turned, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::motifs::{gap, panel, put, widest};
use crate::polyclip::Multi;

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// innen zwischen den Seiten, Tiefe für die Bücher, Höhe der Seiten
    pub w: f64,
    pub d: f64,
    pub h: f64,
    /// Neigung in Grad (trough), Höhe der Leiste hinten (row)
    pub tilt: f64,
    pub rail: f64,
    pub top: String,
    /// Form (Ø 1) als Ausschnitt in den Seiten, leer = keine
    pub motif: Vec<XY>,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// die beiden Seiten sind Teil 0 und 1
    pub pieces: Vec<Piece>,
    pub size: V3,
    /// Feld für Text auf den Seiten
    pub text: Option<[f64; 4]>,
    pub motif: f64,
}

pub fn build(o: &Opts) -> Result<Made, String> {
    if o.kind == "row" { row(o) } else { trough(o) }
}
fn soft(o: &Opts, q: Vec<XY>) -> Multi {
    area_of(if o.tool > 0.0 { soften(&q, o.tool / 2.0, 0.0) } else { q })
}
/// konvexe Hülle gegen den Uhrzeigersinn
fn hull(mut p: Vec<XY>) -> Vec<XY> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let half = |it: &mut dyn Iterator<Item = &XY>| {
        let mut h: Vec<XY> = vec![];
        for q in it {
            while h.len() > 1 && { let (a, b) = (h[h.len() - 2], h[h.len() - 1]); (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]) <= 1e-9 } {
                h.pop();
            }
            h.push(*q);
        }
        h.pop();
        h
    };
    let mut out = half(&mut p.iter());
    out.extend(half(&mut p.iter().rev()));
    out
}

fn trough(o: &Opts) -> Result<Made, String> {
    let (t, w, tool) = (o.t, o.w, o.tool);
    let e = (2.0 * t).max(10.0);
    let a = o.tilt.to_radians();
    let (s, c) = a.sin_cos();
    // Sitz: von der Ecke nach vorn oben; Lehne: von der Ecke nach hinten oben. `d` und `h` sind die Längen der Bretter
    let (seat, back) = (o.d, o.h);
    let (us, ub) = ([-c, s], [s, c]);
    // die Ecke liegt so hoch, dass unter dem Sitz Platz für den Fuß bleibt; der Sitz ist unter der Linie `t` dick
    let low = t * c + e;
    let k: XY = [seat * c + e, low];
    let p = |u: f64, v: f64| -> XY { [k[0] + us[0] * u + ub[0] * v, k[1] + us[1] * u + ub[1] * v] };
    // Querschnitte: Sitz u 0…seat, v −t…0; Lehne steht hinter dem Sitz: u −t…0, v −t…back
    let cross = [p(0.0, -t), p(seat, -t), p(seat, 0.0), p(-t, -t), p(-t, back), p(0.0, back)];
    // --- Seite: alles umhüllt, `e` Rand, unten eine gerade Standfläche
    let ring = hull(cross.to_vec());
    let round = crate::polyoffset::offset_polygon(&ring, e, 0.01).into_iter().next().ok_or("small")?;
    let deep = round.iter().map(|q| q[0]).fold(f64::MIN, f64::max);
    // unten eine breite Standfläche, dazwischen ein flacher Bogen: so steht jede Seite auf zwei Füßen
    let (f0, f1) = (0.12 * deep, 0.97 * deep);
    let outer = hull(round.iter().map(|q| [q[0], q[1].max(0.0)]).chain([[f0, 0.0], [f1, 0.0]]).collect());
    let (m, half, up) = ((f0 + f1) / 2.0, 0.3 * (f1 - f0), (0.5 * e).min(9.0));
    let bow: Vec<XY> = (0..=40).map(|i| 1.0 - i as f64 / 20.0).map(|x| [m + half * x, up * (1.0 - x * x)]).chain([[m - half, -1.0], [m + half, -1.0]]).collect();
    let body = crate::flatkit::cut(area_of(soften(&outer, 5.0, 0.0)), &[area_of(bow)])?;
    let ring: Vec<XY> = body[0][0][..body[0][0].len() - 1].to_vec();
    let (ts, tb) = (tabs(seat, 90.0, t), tabs(back, 90.0, t));
    // Schlitze gedreht: Achse entlang u bzw. v
    let hole = |from: f64, to: f64, along_u: bool| -> Multi {
        let (l, m) = ((to - from + o.play) / 2.0, (from + to) / 2.0);
        let q = slot(-l, -(t + o.play) / 2.0, l, (t + o.play) / 2.0, tool, [true; 4]);
        let (at, ang) = if along_u { (p(m, -t / 2.0), us[1].atan2(us[0])) } else { (p(-t / 2.0, m), ub[1].atan2(ub[0])) };
        area_of(turned(q, ang, at))
    };
    let mut cuts: Vec<Multi> = ts.iter().map(|q| hole(q[0], q[1], true)).collect();
    cuts.extend(tb.iter().map(|q| hole(q[0], q[1], false)));
    let mut out = Made::default();
    if o.motif.len() > 2 {
        // im Dreieck zwischen Sitz und Lehne
        let r = |q: XY| gap(&ring, q).min({ let d = [q[0] - k[0], q[1] - k[1]]; (d[0] * us[0] + d[1] * us[1]).min(d[0] * ub[0] + d[1] * ub[1]) });
        let best = (1..40).flat_map(|i| (1..40).map(move |j| (i, j))).map(|(i, j)| p(seat * i as f64 / 40.0, back * j as f64 / 40.0)).max_by(|a, b| r(*a).total_cmp(&r(*b))).unwrap_or(k);
        let d = 2.0 * (r(best) - (1.5 * t).max(6.0));
        if d > 12.0f64.max(tool) {
            out.motif = d;
            cuts.push(soft(o, put(&o.motif, best, d, 0.0)));
        }
    }
    let side = plate(area_of(ring), &cuts)?;
    let mirror = |m: &Multi| -> Multi { crate::flatkit::mirrored(m, deep) };
    // rechts die Oberseite nach außen (+x), links dasselbe Teil gespiegelt
    out.pieces.push(Piece::new("btrEnd", side.clone(), vec![Place::side([t + w, 0.0, 0.0])]));
    out.pieces.push(Piece::new("btrEnd", mirror(&side), vec![Place { o: [t, deep, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }]));
    // --- Bretter, u = x; Zapfen links und rechts
    let board = |len: f64, at: &[XY], from: f64| -> Result<Multi, String> {
        let mut q = tenons([w, 0.0], [w, len], at, t);
        q.extend(tenons([0.0, len], [0.0, 0.0], &at.iter().rev().map(|q| [len - q[1], len - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(crate::flatkit::rect(0.0, from, w, len), &q, tool)
    };
    // Sitz von rechts nach links gelegt, damit die Oberseite zu den Büchern zeigt
    let q = p(0.0, -t);
    out.pieces.push(Piece::new("btrSeat", board(seat, &ts, 0.0)?, vec![Place { o: [t + w, q[0], q[1]], u: [-1.0, 0.0, 0.0], v: [0.0, us[0], us[1]] }]));
    let q = p(-t, 0.0);
    out.pieces.push(Piece::new("btrBack", board(back, &tb, -t)?, vec![Place { o: [t, q[0], q[1]], u: [1.0, 0.0, 0.0], v: [0.0, ub[0], ub[1]] }]));
    let b = crate::flatkit::span(&out.pieces[0].area);
    out.size = [w + 2.0 * t, b[2] - b[0], b[3] - b[1]];
    Ok(out)
}

fn row(o: &Opts) -> Result<Made, String> {
    let (t, w, d, h, tool) = (o.t, o.w, o.d, o.h, o.tool);
    let e = (1.5 * t).max(8.0);
    let foot = (2.0 * t).max(12.0);
    let deep = d + 2.0 * e + t;
    let across = tabs(d, 90.0, t);
    // --- Seite: u = y, v = z; der Boden liegt von y = e bis e + d auf der Höhe `foot`, die Leiste steht dahinter
    let ring: Vec<XY> = panel(&o.top, deep, h).iter().map(|q| [q[0] + deep / 2.0, q[1]]).collect();
    let mut cuts = mortises([e, foot + t / 2.0], false, &across, t, o.play, tool);
    let yr = e + d + t / 2.0;
    let mut zr = foot + t + 0.12 * h;
    // die Leiste muss unter der Oberkante bleiben, bei einem schrägen Dach wird sie niedriger
    let keep = (1.2 * t).max(4.0) - 0.5;
    let fits = |zr: f64, r: f64| [[yr + t / 2.0, zr + r], [yr - t / 2.0, zr + r]].iter().all(|q| gap(&ring, *q) >= keep);
    let mut rail = o.rail.min(h * 0.6).max(4.0 * t);
    while rail > 4.0 * t && !fits(zr, rail) {
        rail = (rail - 1.0).max(4.0 * t);
    }
    // tiefe, niedrige Seiten mit rundem Kopf: die Leiste rutscht bis kurz über den Boden
    if !fits(zr, rail) {
        zr = foot + t + (0.8 * t).max(4.0);
    }
    if !fits(zr, rail) {
        return Err("small".into());
    }
    let up = tabs(rail, 70.0, t);
    cuts.extend(mortises([yr, zr], true, &up, t, o.play, tool));
    // zwischen den Füßen offen
    let mut body = area_of(ring.clone());
    let fw = 0.22 * deep;
    body = crate::flatkit::cut(body, &[area_of(crate::flatkit::round_rect(fw, -foot, deep - fw, foot - (0.8 * t).max(4.0), (foot - (0.8 * t).max(4.0)) * 0.9))])?;
    let mut out = Made { size: [w + 2.0 * t, deep, h], ..Default::default() };
    // Feld über dem Boden, vor der Leiste
    let f = [e, foot + 2.0 * t + 4.0, e + d - t - 4.0, h];
    let inner: Vec<XY> = vec![[f[0], f[1]], [f[2], f[1]], [f[2], f[3]], [f[0], f[3]]];
    let free = |q: XY| gap(&ring, q).min(gap(&inner, q) + 2.0);
    if o.motif.len() > 2 {
        let (c0, _) = widest(&inner);
        let best = (0..60).map(|i| [c0[0], f[1] + (h - f[1]) * i as f64 / 60.0]).max_by(|a, b| free(*a).total_cmp(&free(*b))).unwrap_or(c0);
        let m = (2.0 * (free(best) - (1.5 * t).max(6.0))).min(0.45 * h);
        if m > 12.0f64.max(tool) {
            out.motif = m;
            cuts.push(soft(o, put(&o.motif, best, m, 0.0)));
        }
    }
    let side = plate(body, &cuts)?;
    if out.motif == 0.0 {
        out.text = Some([f[0] + 0.12 * d, 0.36 * h, f[2] - 0.12 * d, 0.36 * h + 0.3 * h]);
    }
    out.pieces.push(Piece::new("btrEnd", side.clone(), vec![Place::side([t + w, 0.0, 0.0])]));
    out.pieces.push(Piece::new("btrEnd", crate::flatkit::mirrored(&side, deep), vec![Place { o: [t, deep, 0.0], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }]));
    if let Some(b) = &mut out.text {
        // auf der gespiegelten linken Seite liegt das Feld genauso, nur von der anderen Kante gemessen: gemeinsamer Teil
        let (x0, x1) = (b[0].max(deep - b[2]), b[2].min(deep - b[0]));
        (b[0], b[2]) = (x0, x1);
    }
    let strip = |len: f64, at: &[XY]| -> Result<Multi, String> {
        let mut q = tenons([w, 0.0], [w, len], at, t);
        q.extend(tenons([0.0, len], [0.0, 0.0], &at.iter().rev().map(|q| [len - q[1], len - q[0]]).collect::<Vec<_>>(), t));
        with_tenons(crate::flatkit::rect(0.0, 0.0, w, len), &q, tool)
    };
    out.pieces.push(Piece::new("btrSeat", strip(d, &across)?, vec![Place::flat([t, e, foot])]));
    out.pieces.push(Piece::new("btrBack", strip(rail, &up)?, vec![Place::front([t, e + d + t, zr])]));
    Ok(out)
}
pub fn preset(kind: &str) -> Opts {
    let o = Opts { kind: kind.into(), w: 400.0, d: 170.0, h: 130.0, tilt: 22.0, rail: 60.0, top: "arch".into(), motif: vec![], t: 6.0, play: 0.1, tool: 0.0 };
    if kind == "row" { Opts { d: 160.0, h: 210.0, ..o } } else { o }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{circle, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_rack_goes_together() {
        for kind in ["trough", "row"] {
            for (k, t, tool, tilt, top, motif) in [(1.0, 6.0, 0.0, 22.0, "arch", true), (0.7, 3.0, 0.0, 12.0, "house", false), (1.5, 12.0, 6.0, 30.0, "flat", true), (1.2, 10.0, 3.0, 40.0, "arch", false)] {
                let p = preset(kind);
                let o = Opts { w: p.w * k, d: p.d * k, h: p.h * k, tilt, top: top.into(), t, tool, motif: if motif { circle([0.0; 2], 0.5) } else { vec![] }, ..p };
                let name = format!("{kind} {k} {top}");
                let m = build(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&m.pieces, t, 0.03), None, "{name}");
                for p in &m.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(th.0 > 2.9, "{name} {}: {th:?}", p.name);
                }
                assert_eq!(m.motif > 12.0, motif, "{name} {}", m.motif);
                if let Some(b) = m.text {
                    for p in &m.pieces[..2] {
                        assert!(b[2] - b[0] > 20.0 && [[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&p.area, b[k[0]], b[k[1]])), "{name}: {b:?}");
                    }
                }
            }
        }
    }
    /// tiefe, niedrige Seiten mit rundem Kopf: die Leiste liegt tiefer, sonst fände sie keinen Platz
    #[test]
    fn a_low_deep_row_still_has_its_rail() {
        for (d, h, top) in [(170.0, 130.0, "arch"), (200.0, 140.0, "arch"), (160.0, 110.0, "flat")] {
            let o = Opts { w: 400.0, d, h, rail: 60.0, top: top.into(), ..preset("row") };
            let m = build(&o).unwrap_or_else(|e| panic!("{d} {h}: {e}"));
            assert_eq!(clash(&m.pieces, o.t, 0.03), None);
            for p in &m.pieces {
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(p.area.len() == 1 && th.0 > 2.9, "{d} {h} {}: {th:?}", p.name);
            }
        }
    }
    /// die Lehne steht im rechten Winkel zum Sitz, beide um die Neigung gedreht
    #[test]
    fn seat_and_back_make_a_right_angle() {
        let m = trough(&preset("trough")).unwrap();
        let (a, b) = (m.pieces[2].at[0].v, m.pieces[3].at[0].v);
        assert!((a[1] * b[1] + a[2] * b[2]).abs() < 1e-12 && (a[2] - 22f64.to_radians().sin()).abs() < 1e-12);
    }
}
