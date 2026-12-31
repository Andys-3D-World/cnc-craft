//! RÄNDER FÜR DEN FOTORAHMEN, die nicht aus einem glatten Rechteck bestehen: schräge und eingezogene Ecken, weiche Wellen,
//! Briefmarke, Filmstreifen, Oval und alle Umrisse aus contours.rs (Katze, Wolke, Haus …). Bei Oval und Figuren steht das Foto
//! ganz und rechteckig in der Form. Ringe ohne doppelten Endpunkt, gegen den Uhrzeiger, das Foto liegt um (0, 0).
use crate::contours::{contour, field, field_at, settled, ALL};
use crate::flatkit::{area_of, circle, common, cut, material, rect, round_rect, shifted, thinnest, XY};
use crate::motifs::{bounds, gap};
use crate::polyclip::Multi;
use std::f64::consts::PI;

/// neue Ränder mit eigenem Namen; dahinter kommen die Umrisse
pub const EDGES: [&str; 6] = ["chamfer", "ticket", "waves", "stamp", "film", "oval"];

/// Form, in der das Foto steht: Sie wird so groß, dass es ganz hineinpasst. Herz und Sonne sind beim Rahmen eigene Stile
pub fn is_figure(style: &str) -> bool {
    style == "oval" || (ALL.contains(&style) && !matches!(style, "heart" | "sun"))
}
/// so viel Holz bleibt bei einer Figur mindestens um das Foto
pub fn rim(border: f64) -> f64 {
    (0.5 * border).max(6.0)
}

/// Außenlinie; `pw`, `ph` = halbes Maß des Einschubs, `ow`, `oh` = halbes Maß des Rahmens mit geraden Rändern
pub fn outline(style: &str, [pw, ph]: XY, [ow, oh]: XY, border: f64) -> Option<Vec<XY>> {
    Some(match style {
        "chamfer" => crate::signshape::chamfer(ow, oh, 0.9 * border),
        "ticket" => crate::signshape::ticket(ow, oh, 0.6 * border),
        "waves" => {
            let d = 0.25 * border;
            crate::smallparts::bump_rect(ow - d, oh - d, d, 1.5 * border, |f| (1.0 - (2.0 * PI * f).cos()) / 2.0)
        }
        "stamp" => stamp(ow, oh, (0.13 * border).clamp(1.6, 6.0)),
        "film" => round_rect(-ow, -oh, ow, oh, 0.15 * border),
        _ if is_figure(style) => figure(style, pw, ph, rim(border))?,
        _ => return None,
    })
}
/// Umriss `id`, in dem ein Rechteck (±w, ±h) mit mindestens `rim` Rand gerade so Platz hat
pub fn figure(id: &str, w: f64, h: f64, rim: f64) -> Option<Vec<XY>> {
    let mut ring = around(id, w + rim, h + rim)?;
    // eine Kerbe zwischen Ohren oder Blättern kann noch hineinragen: am ganzen Rand des Fotos nachmessen und etwas größer machen
    let edge: Vec<XY> = (-24..=24).map(|i| i as f64 / 24.0).flat_map(|t| [[w * t, -h], [w * t, h], [-w, h * t], [w, h * t]]).collect();
    for _ in 0..12 {
        let low = edge.iter().map(|q| gap(&ring, *q)).fold(f64::MAX, f64::min);
        if low >= rim - 0.05 {
            break;
        }
        let k = 1.0 + (rim - low) / w.min(h);
        ring.iter_mut().for_each(|q| *q = [q[0] * k, q[1] * k]);
    }
    Some(ring)
}
/// Umriss `id`, so groß, dass das Rechteck (±w, ±h) darin liegt
fn around(id: &str, w: f64, h: f64) -> Option<Vec<XY>> {
    if id == "oval" {
        // die Ecken des Rechtecks liegen auf dem Oval
        let k = 2f64.sqrt();
        return Some(circle([0.0; 2], k * w.max(h)).into_iter().map(|q| [q[0] * w / w.max(h), q[1] * h / w.max(h)]).collect());
    }
    let c = contour(id, 200.0)?;
    let f = field(&c, w / h, 0.01)?;
    let (at, k) = ([(f[0] + f[2]) / 2.0, (f[1] + f[3]) / 2.0], 2.0 * w / (f[2] - f[0]));
    Some(c.into_iter().map(|q| [(q[0] - at[0]) * k, (q[1] - at[1]) * k]).collect())
}
/// Briefmarke: halbe Kreise in gleichen Abständen aus allen vier Seiten genommen
fn stamp(w: f64, h: f64, r: f64) -> Vec<XY> {
    let side = |a: XY, b: XY| -> Vec<XY> {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let e = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        // Zähne dazwischen und an den Ecken gleich breit und mindestens 2,6 mm: dünnere brechen ab
        let tooth = (1.7 * r).max(2.6);
        let n = ((l - tooth) / (2.0 * r + tooth)).floor().max(1.0);
        let tooth = (l - 2.0 * r * n) / (n + 1.0);
        let k = ((4.0 * r).ceil() as usize).max(8);
        let mut p = vec![a];
        for i in 0..n as usize {
            let m = tooth + r + i as f64 * (2.0 * r + tooth);
            // nach innen ist links von der Richtung a → b
            p.extend((0..=k).map(|j| PI * j as f64 / k as f64).map(|t| (m - r * t.cos(), r * t.sin())).map(|(s, d)| [a[0] + e[0] * s - e[1] * d, a[1] + e[1] * s + e[0] * d]));
        }
        p
    };
    [side([-w, -h], [w, -h]), side([w, -h], [w, h]), side([w, h], [-w, h]), side([-w, h], [-w, -h])].concat()
}
/// Löcher eines Filmstreifens links und rechts neben dem Fenster (nur in der vorderen Lage)
pub fn film_holes(ow: f64, oh: f64, border: f64) -> Vec<Vec<XY>> {
    if border < 9.0 {
        return vec![];
    }
    let (w, h) = (0.4 * border, 0.52 * border);
    let n = ((2.0 * oh - 0.2 * border) / (1.75 * h)).floor().max(1.0) as usize;
    let step = (2.0 * oh - 0.2 * border) / n as f64;
    [-1.0, 1.0]
        .iter()
        .flat_map(|s| (0..n).map(move |i| [s * (ow - 0.42 * border), (i as f64 - (n as f64 - 1.0) / 2.0) * step]))
        .map(|c| round_rect(c[0] - w / 2.0, c[1] - h / 2.0, c[0] + w / 2.0, c[1] + h / 2.0, 0.22 * w))
        .collect()
}
/// linker und rechter Rand der Form auf der Höhe `y`
fn across(ring: &[XY], y: f64) -> Option<(f64, f64)> {
    let n = ring.len();
    let hits = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).filter(|(a, b)| (a[1] > y) != (b[1] > y)).map(|(a, b)| a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]));
    let (lo, hi) = hits.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
    (lo < hi).then_some((lo, hi))
}
/// Zum Hinstellen: unten so weit gerade abgeschnitten, dass die Kante `need` breit ist, höchstens bis zur Höhe `top`
pub fn stand_flat(ring: Vec<XY>, need: f64, top: f64) -> Vec<XY> {
    let b = bounds(&ring);
    let wide = |y: f64| across(&ring, y).is_some_and(|(l, r)| r - l >= need && l < -need / 4.0 && r > need / 4.0);
    if b[1] + 0.5 >= top || wide(b[1] + 0.3) {
        return ring;
    }
    let n = ((top - b[1]) / 0.25).ceil() as usize;
    let y = (1..n).map(|i| b[1] + 0.25 * i as f64).find(|&y| wide(y)).unwrap_or(top);
    let half = rect(b[0] - 9.0, y, b[2] + 9.0, b[3] + 9.0);
    let cut = common(area_of(ring.clone()), half).ok().and_then(|m| m.into_iter().filter_map(|p| p.into_iter().next()).max_by_key(Vec::len));
    match cut {
        Some(mut r) if r.len() > 3 => {
            r.pop();
            r
        }
        _ => ring,
    }
}
/// zwei Löcher zum Aufhängen, gleich hoch und so weit oben wie möglich: `near` vom Rand und neben dem Foto (±pw, ±ph)
pub fn hang_pair(ring: &[XY], [pw, ph]: XY, near: f64) -> Option<[XY; 2]> {
    let b = bounds(ring);
    let half = b[2].min(-b[0]);
    let free = |x: f64, y: f64| (y >= ph + near || x >= pw + near) && gap(ring, [x, y]) >= near && gap(ring, [-x, y]) >= near;
    (8..=80)
        .map(|k| half * k as f64 / 100.0)
        .filter(|x| *x > near + 2.0)
        .filter_map(|x| (0..200).map(|i| b[3] - (b[3] + 0.3 * ph) * i as f64 / 200.0).find(|&y| free(x, y)).map(|y| (x, y)))
        .max_by(|a, b| (a.1 + 0.5 * a.0).total_cmp(&(b.1 + 0.5 * b.0)))
        .map(|(x, y)| [[-x, y], [x, y]])
}
/// Der Einschub ist oben offen und schneidet durch Ohren, Blätter und Spitzen: lose Stücke und Späne unter 2,5 mm kommen weg
pub fn one_piece(m: Multi) -> Multi {
    let big = |m: Multi| -> Multi { m.into_iter().max_by(|a, b| material(&vec![a.clone()]).total_cmp(&material(&vec![b.clone()]))).into_iter().collect() };
    let m = big(m);
    if thinnest(&m).is_none_or(|t| t.0 >= 2.5) {
        return m;
    }
    match shifted(&m, -1.3).and_then(|q| shifted(&big(q), 1.3)) {
        Ok(q) if !q.is_empty() => big(q),
        _ => m,
    }
}
/// Trifft die Kante des Einschubs oben einen Zahn oder eine Welle, bliebe daneben ein Span stehen: dort den Einschub etwas weiten
pub fn flare(m: Multi, [pw, ph]: [f64; 2], top: f64) -> Result<Multi, String> {
    let ok = |m: &Multi| thinnest(m).is_none_or(|t| t.0 >= 2.2);
    let mut out = m.clone();
    for k in 1..=12 {
        if ok(&out) {
            return Ok(out);
        }
        let d = 0.5 * k as f64;
        out = cut(m.clone(), &[rect(-pw - d, ph, pw + d, top)])?;
    }
    Ok(if ok(&out) { out } else { m })
}
/// Feld für den Text unter (`bottom`) oder über (`top`) dem Fenster einer Figur; `wy` = halbe Höhe des Fensters
pub fn text_spot(ring: &[XY], wy: f64, at: &str) -> Option<[f64; 4]> {
    let b = bounds(ring);
    let part = if at == "top" { rect(b[0] - 9.0, wy, b[2] + 9.0, b[3] + 9.0) } else { rect(b[0] - 9.0, b[1] - 9.0, b[2] + 9.0, -wy) };
    let mut p = common(area_of(ring.to_vec()), part).ok()?.into_iter().filter_map(|p| p.into_iter().next()).max_by(|a, b| wide(a).total_cmp(&wide(b)))?;
    p.pop();
    // Luft zum Fenster und zum Rand, bei wenig Platz weniger
    let b = bounds(&p);
    [(0.16 * (b[3] - b[1])).clamp(1.5, 5.0), 1.5].iter().find_map(|rim| field_at(&p, 0.0, 4.0, *rim).filter(|f| f[3] - f[1] >= 3.0).map(|f| settled(&p, f, *rim, &[])))
}
fn wide(r: &[XY]) -> f64 {
    let b = bounds(r);
    b[2] - b[0]
}
/// Daumenloch in der Rückwand: Das Foto steckt in einer Figur tief, damit schiebt man es wieder nach oben heraus
pub fn thumb_slot([pw, ph]: XY) -> Vec<XY> {
    let r = 9f64.min(0.35 * pw).min(0.35 * ph);
    let (lo, hi) = (-0.65 * ph, (0.25 * ph).max(-0.65 * ph + 2.0 * r));
    round_rect(-r, lo, r, hi, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, wood};
    use crate::smallparts::{build, Job};
    use serde_json::{json, Value};

    fn frame(style: &str, w: f64, h: f64, border: f64, stand: bool) -> (Vec<Multi>, Value) {
        let v = json!({ "photoW": w, "photoH": h, "border": border, "overlap": 4, "clear": 0.5, "style": style, "hanger": true, "textAt": "bottom", "stand": stand, "thick": 9 });
        let r = build(&Job { kind: "frame".into(), v }).unwrap();
        (r["parts"].as_array().unwrap().iter().map(|p| serde_json::from_value(p["cut"].clone()).unwrap()).collect(), r)
    }
    fn styles() -> Vec<&'static str> {
        EDGES.iter().chain(&ALL).copied().filter(|s| !matches!(*s, "heart" | "sun")).collect()
    }

    /// every edge and every figure: three layers of one piece each, the whole photo with room around it, a slot open at the top,
    /// nothing thin, holes for hanging beside the photo
    #[test]
    fn every_photo_frame_holds() {
        let mut bad: Vec<String> = vec![];
        let mut check = |ok: bool, text: String| if !ok { bad.push(text) };
        for style in styles() {
            for (w, h) in [(100.0, 150.0), (150.0, 100.0), (90.0, 90.0)] {
                for border in [12.0, 20.0, 40.0] {
                    let (p, r) = frame(style, w, h, border, false);
                    let name = format!("{style} {w}x{h} border {border}");
                    let (pw, ph) = (w / 2.0 + 0.5, h / 2.0 + 0.5);
                    assert_eq!(p.len(), 3, "{name}");
                    let ring = &p[0][0][0][1..];
                    let free = if is_figure(style) { rim(border) } else { 0.6 * border };
                    for q in [[-pw, -ph], [pw, -ph], [pw, ph], [-pw, ph], [0.0, ph], [0.0, -ph], [pw, 0.0], [-pw, 0.0]] {
                        check(gap(ring, q) > free - 0.6, format!("{name}: {q:?} {}", gap(ring, q)));
                    }
                    check((p[0].len(), p[1].len(), p[1][0].len(), p[2].len()) == (1, 1, 1, 1), format!("{name}: pieces"));
                    check(p[2][0].len() == if is_figure(style) { 4 } else { 3 }, format!("{name}: holes in the back {}", r["warnings"]));
                    for (k, m) in p.iter().enumerate() {
                        let t = thinnest(m).map_or(99.0, |t| t.0);
                        check(t > 2.0, format!("{name}: layer {k} only {t:.2} {:?}", thinnest(m)));
                    }
                    // die Löcher zum Aufhängen liegen neben dem Foto
                    for hole in p[2][0].iter().skip(1).take(2) {
                        check(hole.iter().all(|q| q[0].abs() > pw || q[1] > ph), format!("{name}: hole behind the photo"));
                    }
                    let b = span(&p[0]);
                    println!("{name}: {:.0} x {:.0}, text {}", b[2] - b[0], b[3] - b[1], r["parts"][0]["textBox"]);
                }
            }
        }
        assert!(bad.is_empty(), "{} of them:\n{}", bad.len(), bad.join("\n"));
    }

    /// on feet: a straight edge at the bottom, wide enough for both, and the photo keeps its wood
    #[test]
    fn figures_stand_on_a_straight_edge() {
        for style in styles().into_iter().filter(|s| is_figure(s)) {
            for (w, h) in [(100.0, 150.0), (150.0, 100.0), (60.0, 60.0)] {
                let (p, _) = frame(style, w, h, 20.0, true);
                assert_eq!(p.len(), 5, "{style}");
                let b = span(&p[0]);
                let ring = &p[0][0][0][1..];
                let (l, r) = across(ring, b[1] + 0.3).unwrap();
                assert!(r - l >= (0.7 * w).max(50.0) - 0.01 && l < -10.0 && r > 10.0, "{style}: {l} {r}");
                assert!(b[1] <= -h / 2.0 - 5.5 + 1e-9 && p.iter().take(3).all(|m| m.len() == 1), "{style}: {b:?}");
                assert!(wood(&p[2]) > 0.0);
            }
        }
        // by hand: a tip of 45 degrees cut where it is 20 wide
        let r = stand_flat(vec![[0.0, 0.0], [50.0, 50.0], [0.0, 100.0], [-50.0, 50.0]], 20.0, 40.0);
        assert!((bounds(&r)[1] - 10.0).abs() < 0.3, "{:?}", bounds(&r));
    }

    #[test]
    #[ignore = "writes a picture: SHEET=file.svg"]
    fn sheet_of_frames() {
        let st: Vec<_> = styles().into_iter().flat_map(|s| frame(s, 100.0, 150.0, 20.0, false).0.into_iter().take(3).map(|m| (m, vec![]))).collect();
        crate::flatkit::sheet(&std::env::var("SHEET").unwrap(), &st);
    }
}
