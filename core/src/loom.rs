//! WEBRAHMEN: vier gesteckte Leisten, ein Rahmen aus einem Stück mit Füßen oder eine runde Scheibe. Dazu Schiffchen, Nadel, Kamm
//! und Webgatter (abwechselnd Schlitz und Loch: damit hebt man jeden zweiten Faden auf einmal).
use crate::flatkit::{area_of, circle, cut, rect, round_rect, slot, soften, tidy, turned, union, XY};
use crate::kit::{plate, Piece, Place};
use crate::polyclip::Multi;

pub const KINDS: [&str; 3] = ["bars", "frame", "round"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// Webbreite und Länge zwischen den Kerben; bei `round` ist `w` der Durchmesser
    pub w: f64,
    pub h: f64,
    /// Abstand der Kettfäden, Breite und Tiefe der Kerben
    pub pitch: f64,
    pub notch: f64,
    pub deep: f64,
    /// Breite der Leisten
    pub bar: f64,
    /// `frame`: Füße, in denen er schräg steht
    pub feet: bool,
    pub shuttles: usize,
    pub needle: bool,
    pub comb: bool,
    pub heddle: bool,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Loom {
    pub pieces: Vec<Piece>,
    pub text: Option<(usize, [f64; 4])>,
    /// der Text läuft von unten nach oben
    pub upright: bool,
    /// Größe des Rahmens ohne Zubehör
    pub size: [f64; 3],
    pub threads: usize,
    /// Verlauf der Kettfäden im Raum, nur zum Zeigen
    pub warp: Vec<[[f64; 3]; 2]>,
}

/// Kettfäden auf der Breite `w`
pub fn threads(w: f64, pitch: f64) -> usize {
    ((w / pitch + 1e-9).floor() as usize + 1).max(2)
}
/// Breite einer Kerbe: der Fräser muss hinein
pub fn notch(o: &Opts) -> f64 {
    if o.tool > 0.0 { o.notch.max(o.tool + 0.05) } else { o.notch }
}
/// Holz zwischen Schlitz und Loch im Webgatter
pub fn heddle_web(o: &Opts) -> f64 {
    o.pitch - heddle_gap(o)
}
/// so breit sind Schlitze und Löcher im Webgatter
fn heddle_gap(o: &Opts) -> f64 {
    if o.tool > 0.0 { 2.0f64.max(o.tool + 0.05) } else { 2.0 }
}

pub fn loom(o: &Opts) -> Result<Loom, String> {
    if o.pitch - notch(o) < 1.2 || o.deep > 0.5 * o.bar {
        return Err("notch".into());
    }
    let mut l = match o.kind.as_str() {
        "bars" => bars(o)?,
        "frame" => frame(o)?,
        _ => round(o)?,
    };
    // Zubehör liegt rechts daneben, eins hinter dem anderen
    let (x, mut y) = (l.size[0] / 2.0 + 25.0, 0.0);
    for (name, area, n) in extras(o)? {
        let b = crate::flatkit::span(&area);
        let at = (0..n).map(|_| { let p = Place::flat([x - b[0], y - b[1], 0.0]); y += b[3] - b[1] + 12.0; p }).collect();
        l.pieces.push(Piece::new(name, area, at));
    }
    Ok(l)
}

/// Mitte der Fäden, um 0 verteilt
fn rows(o: &Opts) -> Vec<f64> {
    let n = threads(o.w, o.pitch);
    (0..n).map(|i| (i as f64 - (n - 1) as f64 / 2.0) * o.pitch).collect()
}

fn bars(o: &Opts) -> Result<Loom, String> {
    let (t, tool, g) = (o.t, o.tool, notch(o));
    // die Kettleisten stehen höher als die Seiten, damit unter den Fäden Platz ist
    let (low, high) = (o.bar, o.bar + 12.0);
    let over = (2.0 * t).max(12.0);
    let xs = o.w / 2.0 + 14.0 + t / 2.0;
    if o.h < 60.0 || low < 20.0 {
        return Err("small".into());
    }
    let half = low / 2.0;
    let wide = (t + o.play) / 2.0;
    let warp = {
        let l = xs + t / 2.0 + over;
        let ring = soften(&[[-l, 0.0], [l, 0.0], [l, high], [-l, high]], 5.0, 0.0);
        let mut q: Vec<Multi> = rows(o).iter().map(|x| rect(x - g / 2.0, high - o.deep, x + g / 2.0, high + 5.0)).collect();
        q.extend([-xs, xs].map(|x| area_of(slot(x - wide, -5.0, x + wide, half + o.play / 2.0, tool, [false, false, true, true]))));
        plate(area_of(tidy(ring)), &q)?
    };
    let side = {
        let l = o.h + 2.0 * (t / 2.0 + over);
        let c = [over + t / 2.0, l - over - t / 2.0];
        let ring = soften(&[[0.0, 0.0], [l, 0.0], [l, low], [0.0, low]], 5.0, 0.0);
        plate(area_of(tidy(ring)), &c.map(|x| area_of(slot(x - wide, half - o.play / 2.0, x + wide, low + 5.0, tool, [true, true, false, false]))))?
    };
    let y0 = over + t / 2.0;
    let pieces = vec![
        Piece::new("loomBar", warp, vec![Place::front([0.0, y0 + t / 2.0, 0.0]), Place::front([0.0, y0 + o.h + t / 2.0, 0.0])]),
        Piece::new("loomSide", side, [-xs, xs].map(|x| Place::side([x - t / 2.0, 0.0, 0.0])).to_vec()),
    ];
    let z = high - o.deep + 0.6;
    let warp = rows(o).iter().map(|x| [[*x, y0 - t / 2.0, z], [*x, y0 + o.h + t / 2.0, z]]).collect::<Vec<_>>();
    let e = xs - t / 2.0 - 6.0;
    Ok(Loom { pieces, text: Some((0, [-e, 6.0, e, high - o.deep - 6.0])), upright: false, size: [2.0 * (xs + t / 2.0 + over), o.h + 2.0 * y0, high], threads: warp.len(), warp })
}

fn frame(o: &Opts) -> Result<Loom, String> {
    let (t, tool, g) = (o.t, o.tool, notch(o));
    let (w, h) = (o.w + 2.0 * o.bar, o.h);
    let hole = [-o.w / 2.0 - 4.0, o.bar, o.w / 2.0 + 4.0, h - o.bar];
    if hole[3] - hole[1] < 40.0 {
        return Err("small".into());
    }
    let mut q: Vec<Multi> = vec![area_of(round_rect(hole[0], hole[1], hole[2], hole[3], 8.0f64.max(tool / 2.0)))];
    for x in rows(o) {
        q.push(rect(x - g / 2.0, h - o.deep, x + g / 2.0, h + 5.0));
        q.push(rect(x - g / 2.0, -5.0, x + g / 2.0, o.deep));
    }
    let area = plate(area_of(round_rect(-w / 2.0, 0.0, w / 2.0, h, 8.0)), &q)?;
    // über die Leisten mit den Kerben laufen die Fäden: der Text steht auf dem linken Holm, über dem Fuß
    let low = if o.feet { 46.0 } else { 10.0 };
    let text = (h - low > 60.0).then_some((0, [-w / 2.0 + 4.0, low, -o.w / 2.0 - 8.0, h - 10.0]));
    let mut out = Loom { threads: rows(o).len(), text, upright: true, ..Default::default() };
    if !o.feet {
        out.pieces = vec![Piece::new("loomFrame", area, vec![Place::flat([0.0, 0.0, 0.0])])];
        out.size = [w, h, t];
        out.warp = rows(o).iter().map(|x| [[*x, o.deep, t + 0.2], [*x, h - o.deep, t + 0.2]]).collect();
        return Ok(out);
    }
    // 12° nach hinten geneigt; der Fuß reicht hinten so weit, dass der Rahmen nicht kippt
    let (s, c) = 12f64.to_radians().sin_cos();
    let (rise, foot) = (10.0, 44.0);
    let (front, back) = (0.18 * h + 12.0, h * s + 0.12 * h + 12.0);
    let p = Place { o: [0.0, 0.0, rise + t * s], u: [1.0, 0.0, 0.0], v: [0.0, s, c] };
    // in der Ebene des Fußes: Schlitz entlang (s, c), quer dazu die Dicke nach vorn (−c, s)
    let at = |v: f64, d: f64| [v * s - d * c, rise + t * s + v * c + d * s];
    let (a, b) = (-o.play / 2.0, t + o.play / 2.0);
    let gap = area_of(vec![at(0.0, b), at(0.0, a), at(90.0, a), at(90.0, b)]);
    let gap = if tool > 0.0 {
        // Platz für den runden Fräser in den beiden unteren Ecken
        let r = tool / 2.0 / 2f64.sqrt();
        union(gap, &[area_of(circle(at(r, b - r), tool / 2.0)), area_of(circle(at(r, a + r), tool / 2.0))])?
    } else {
        gap
    };
    let shape = soften(&[[-front, 0.0], [back, 0.0], [back, 12.0], [0.35 * foot, foot], [-0.55 * foot, foot], [-front, 12.0]], 4.0, 4.0);
    let leg = cut(area_of(tidy(shape)), &[gap])?;
    let xs = o.w / 2.0 + 4.0 + (o.bar - 4.0) / 2.0;
    out.pieces = vec![Piece::new("loomFrame", area, vec![p]), Piece::new("loomFoot", leg, [-xs, xs].map(|x| Place::side([x - t / 2.0, 0.0, 0.0])).to_vec())];
    out.size = [w, front + back, rise + t * s + h * c];
    out.warp = rows(o).iter().map(|x| [o.deep, h - o.deep].map(|v| { let q = at(v, t + 0.2); [*x, q[0], q[1]] })).collect();
    Ok(out)
}

fn round(o: &Opts) -> Result<Loom, String> {
    let (r, g) = (o.w / 2.0, notch(o));
    // ungerade viele Kerben: nur dann wandert das Muster Reihe um Reihe weiter
    let n = (std::f64::consts::TAU * (r - o.deep) / o.pitch).floor() as usize;
    let n = if n % 2 == 0 { n - 1 } else { n };
    if n < 7 || r < o.bar + 20.0 {
        return Err("small".into());
    }
    let turn = std::f64::consts::TAU / n as f64;
    let mut q = vec![area_of(circle([0.0, 0.0], r - o.bar))];
    q.extend((0..n).map(|i| area_of(turned(vec![[r - o.deep, -g / 2.0], [r + 5.0, -g / 2.0], [r + 5.0, g / 2.0], [r - o.deep, g / 2.0]], i as f64 * turn, [0.0; 2]))));
    let ring = plate(area_of(circle([0.0, 0.0], r)), &q)?;
    let z = o.t + 0.2;
    // die Fäden laufen quer durch die Mitte
    let warp = (0..n).map(|i| { let (a, b) = (i as f64 * turn, (i + n / 2) as f64 * turn); [[(r - o.deep) * a.cos(), r + (r - o.deep) * a.sin(), z], [(r - o.deep) * b.cos(), r + (r - o.deep) * b.sin(), z]] }).collect();
    Ok(Loom { pieces: vec![Piece::new("loomRing", ring, vec![Place::flat([0.0, r, 0.0])])], text: None, upright: false, size: [o.w, o.w, o.t], threads: n, warp })
}

/// Schiffchen, Nadel, Kamm, Webgatter mit ihrer Anzahl
fn extras(o: &Opts) -> Result<Vec<(&'static str, Multi, usize)>, String> {
    let (t, tool) = (o.t, o.tool);
    let mut out = vec![];
    if o.shuttles > 0 {
        // breite Kerben an beiden Enden halten den Faden
        let (l, w) = ((0.75 * o.w).clamp(110.0, 260.0), 34.0);
        let m = 9.0f64.max(tool + 0.5);
        let ring = [[-l / 2.0, -w / 2.0], [l / 2.0, -w / 2.0], [l / 2.0, -m / 2.0], [l / 2.0 - 22.0, -m / 2.0], [l / 2.0 - 22.0, m / 2.0], [l / 2.0, m / 2.0], [l / 2.0, w / 2.0], [-l / 2.0, w / 2.0], [-l / 2.0, m / 2.0], [-l / 2.0 + 22.0, m / 2.0], [-l / 2.0 + 22.0, -m / 2.0], [-l / 2.0, -m / 2.0]];
        out.push(("loomShuttle", area_of(tidy(soften(&ring, 4.0, 0.49 * m))), o.shuttles));
    }
    if o.needle {
        let eye = 3.0f64.max(tool + 0.1);
        let w = eye + 2.0 * 3.0f64.max(0.9 * t);
        let l = 150.0;
        let ring = tidy(soften(&[[0.0, -0.8], [30.0, -w / 2.0], [l, -w / 2.0], [l, w / 2.0], [30.0, w / 2.0], [0.0, 0.8]], 0.7, 20.0));
        // hinten rund
        let body = union(area_of(ring), &[area_of(circle([l, 0.0], w / 2.0))])?;
        out.push(("loomNeedle", cut(body, &[area_of(round_rect(l - 14.0, -eye / 2.0, l, eye / 2.0, 0.499 * eye))])?, 1));
    }
    if o.comb {
        // Zinken greifen zwischen die Kettfäden; bei engem Abstand nur in jede zweite, dritte … Lücke
        let p = o.pitch * (6.0f64.max(2.0 * tool + 1.0).max(3.0 + tool) / o.pitch).ceil().max(1.0);
        let tooth = (0.5 * p).max(3.0);
        let n = ((0.6 * o.w).clamp(60.0, 110.0) / p).round().max(4.0) as usize;
        let w = (n - 1) as f64 * p + tooth;
        let mut ring: Vec<XY> = vec![[0.0, 0.0]];
        for i in 0..n {
            let x = i as f64 * p;
            if i > 0 {
                ring.push([x, 0.0]);
            }
            ring.extend([[x, -32.0], [x + tooth, -32.0], [x + tooth, 0.0]]);
        }
        ring.extend([[w, 16.0], [0.68 * w, 34.0], [0.68 * w, 80.0], [0.32 * w, 80.0], [0.32 * w, 34.0], [0.0, 16.0]]);
        out.push(("loomComb", area_of(tidy(soften(&ring, 0.45 * tooth.min(8.0), (0.49 * (p - tooth)).min(2.0).max(tool / 2.0)))), 1));
    }
    if o.heddle && o.kind != "round" {
        if heddle_web(o) < 1.5 {
            return Err("heddle".into());
        }
        let s = heddle_gap(o);
        let (hh, slit) = (110.0, 78.0);
        let xs = rows(o);
        let w = xs[xs.len() - 1] - xs[0] + 2.0 * 14.0;
        let q: Vec<Multi> = xs
            .iter()
            .enumerate()
            .map(|(i, x)| if i % 2 == 0 { area_of(round_rect(x - s / 2.0, (hh - slit) / 2.0, x + s / 2.0, (hh + slit) / 2.0, 0.49 * s)) } else { area_of(circle([*x, hh / 2.0], s / 2.0)) })
            .collect();
        out.push(("loomHeddle", plate(area_of(round_rect(-w / 2.0, 0.0, w / 2.0, hh, 6.0)), &q)?, 1));
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) fn defaults(kind: &str) -> Opts {
    Opts { kind: kind.into(), w: 180.0, h: 230.0, pitch: 7.5, notch: 1.6, deep: 6.0, bar: 28.0, feet: true, shuttles: 2, needle: true, comb: true, heddle: true, t: 4.0, play: 0.15, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_loom_goes_together() {
        for kind in KINDS {
            for (w, h, pitch, bar, t, tool) in [(180.0, 230.0, 7.5, 28.0, 4.0, 0.0), (120.0, 160.0, 5.0, 24.0, 3.0, 0.0), (400.0, 500.0, 10.0, 40.0, 9.0, 3.0), (300.0, 300.0, 12.0, 30.0, 6.0, 4.0)] {
                let o = Opts { w, h, pitch, bar, t, tool, ..defaults(kind) };
                let l = loom(&o).unwrap();
                let name = format!("{kind} {w} {t}");
                assert_eq!(clash(&l.pieces, t, 0.03), None, "{name}");
                for p in &l.pieces {
                    assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                    let th = thinnest(&p.area).unwrap_or((9.0, [0.0; 2]));
                    assert!(th.0 > 1.4, "{name} {}: {th:?}", p.name);
                }
                if let Some((i, q)) = l.text {
                    assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&l.pieces[i].area, q[k[0]], q[k[1]])), "{name}: {q:?}");
                }
                assert_eq!(l.warp.len(), l.threads);
                assert!(kind != "round" || l.threads % 2 == 1);
            }
        }
        assert_eq!(loom(&Opts { pitch: 2.5, ..defaults("bars") }).unwrap_err(), "notch");
        assert_eq!(loom(&Opts { pitch: 2.9, ..defaults("bars") }).unwrap_err(), "heddle");
    }
    /// von Hand: 180 breit, alle 7,5 mm ein Faden: 25 Fäden; das Gatter hat 13 Schlitze und 12 Löcher auf denselben Plätzen
    #[test]
    fn threads_meet_the_heddle() {
        let l = loom(&defaults("bars")).unwrap();
        assert_eq!(l.threads, 25);
        let h = &l.pieces.iter().find(|p| p.name == "loomHeddle").unwrap().area;
        let tall = |r: &Vec<XY>| { let b = span(&vec![vec![r.clone()]]); (b[3] - b[1], (b[0] + b[2]) / 2.0) };
        let mut gaps: Vec<(f64, f64)> = h[0][1..].iter().map(tall).collect();
        gaps.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!((gaps.len(), gaps.iter().filter(|g| g.0 > 50.0).count()), (25, 13));
        for (g, w) in gaps.iter().zip(&l.warp) {
            assert!((g.1 - w[0][0]).abs() < 1e-3, "{g:?} {w:?}");
        }
        // der Faden liegt in der Kerbe der Leiste, darunter ist Holz
        let bar = &l.pieces[0];
        for w in &l.warp {
            let q = bar.at[0].back([w[0][0], bar.at[0].o[1] - 2.0, w[0][2]]);
            assert!(!inside(&bar.area, q[0], q[1]) && inside(&bar.area, q[0], q[1] - 1.0));
        }
    }
}
