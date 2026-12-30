//! SCHNEIDEBRETT: ein Brett mit Griff oder als Motiv, auf Wunsch mit Saftrille, runden Mulden (Ei, Schälchen) und Aufhängeloch.
//! Rille und Mulden entstehen nur mit der Fräse. Ist der Fräser so breit wie die Rille, fährt er einmal auf ihrer Mittellinie,
//! sonst wird sie als Tasche ausgeräumt.
//! Lage: x nach rechts, y nach oben, die Mitte des Bretts (ohne Griff) ist (0, 0). Platten in mm.
use crate::contours::{join, ALL};
use crate::flatkit::{area_of, circle, cut, rect, ribbon, round_rect, soften, span, tidy_by, union, XY};
use crate::motifs::{gap, widest};
use crate::polyclip::Multi;
use crate::polyoffset::{offset_polygon, polygon_area};
use crate::seasonshapes::{ellipse, smooth_half};

pub const SHAPES: [&str; ALL.len() + 5] = join(&["rect", "paddle", "round", "pizza", "oval"], &[]);
/// davon hier gezeichnet (mit Stiel, Schwanz oder Flosse), der Rest kommt aus contours.rs
const DRAWN: [&str; 4] = ["apple", "pear", "pig", "fish"];
pub const PLACES: [&str; 3] = ["bottom", "middle", "handle"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    /// Brett ohne Griff; bei „round“ und „pizza“ zählt nur die Breite
    pub w: f64,
    pub d: f64,
    pub radius: f64,
    /// Griff (nur „paddle“ und „pizza“): Länge und Breite
    pub hl: f64,
    pub hw: f64,
    /// Ø des Aufhängelochs, 0 = keins
    pub hang: f64,
    pub groove: bool,
    /// Abstand der Rille vom Rand, Breite der Rille
    pub edge: f64,
    pub gw: f64,
    /// Mulden und ihr Ø
    pub wells: usize,
    pub well: f64,
    /// wo der Name steht
    pub place: String,
    /// Fräser, 0 = ohne (Laser und Bilder)
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub area: Multi,
    /// Saftrille als Fläche (so breit, wie sie wirklich wird)
    pub groove: Multi,
    /// nur wenn der Fräser die ganze Rille auf einmal fräst: ihre Mittellinie
    pub path: Option<Vec<XY>>,
    /// Breite der Rille, wie sie wirklich wird
    pub gw: f64,
    pub wells: Vec<(XY, f64)>,
    pub text: Option<[f64; 4]>,
    pub size: XY,
    /// Rille, Mulden oder Loch haben keinen Platz
    pub no_groove: bool,
    pub no_wells: bool,
    pub no_hang: bool,
}

/// Bretter sind groß: kleine Haken vom Abrunden bis 0,3 mm weglassen
fn tidy(p: Vec<XY>) -> Vec<XY> {
    tidy_by(p, 0.3)
}
fn biggest(m: Multi) -> Vec<XY> {
    let mut r = m.into_iter().filter_map(|p| p.into_iter().next()).max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).unwrap_or_default();
    if r.len() > 1 && r[0] == r[r.len() - 1] {
        r.pop();
    }
    r
}
/// ein Motiv, ungefähr `w` breit (gezeichnet 1000 breit): Umriss, der Teil davon ohne Stiel, Blatt oder Flosse (für Rille und Name) und die Mitte des Aufhängelochs
fn figure(id: &str, w: f64) -> Result<(Vec<XY>, Vec<XY>, XY), String> {
    let c = |x: f64, y: f64| (x * 1000.0, y * 1000.0, false);
    let el = |x: f64, y: f64, rx: f64, ry: f64, rot: f64| ellipse(x, y, rx, ry, rot, 180);
    let (body, more, round, at): (Vec<XY>, Vec<Multi>, XY, XY) = match id {
        "apple" => {
            let body = smooth_half(&[c(0.0, -0.43), c(0.13, -0.46), c(0.32, -0.36), c(0.46, -0.1), c(0.47, 0.13), c(0.36, 0.32), c(0.17, 0.36), c(0.0, 0.3)], 24);
            let stem = ribbon(&(0..=12).map(|i| i as f64 / 12.0).map(|k| [90.0 * k * k, 240.0 + 310.0 * k]).collect::<Vec<_>>(), 95.0);
            (body, vec![stem, area_of(el(215.0, 470.0, 180.0, 78.0, 0.5))], [25.0, 30.0], [0.0, 300.0])
        }
        "pear" => {
            let body = smooth_half(&[c(0.0, -0.62), c(0.2, -0.6), c(0.42, -0.42), c(0.47, -0.16), c(0.36, 0.1), c(0.24, 0.32), c(0.2, 0.5), c(0.11, 0.62), c(0.0, 0.65)], 24);
            let stem = ribbon(&(0..=12).map(|i| i as f64 / 12.0).map(|k| [60.0 * k * k, 580.0 + 240.0 * k]).collect::<Vec<_>>(), 105.0);
            (body, vec![stem], [30.0, 40.0], [0.0, 660.0])
        }
        "pig" => {
            let leg = |x: f64| area_of(round_rect(x, -370.0, x + 130.0, -100.0, 35.0));
            let ear = area_of(vec![[225.0, 190.0], [400.0, 130.0], [400.0, 330.0]]);
            // Ringelschwanz, das kleine Loch darin fällt weg
            let tail = ribbon(&(0..=60).map(|i| 0.4 + 5.4 * i as f64 / 60.0).map(|a| [-445.0 - 6.0 * a + 42.0 * a.sin(), 50.0 + 66.0 * (1.0 - a.cos())]).collect::<Vec<_>>(), 45.0);
            (el(-50.0, 20.0, 400.0, 245.0, 0.0), vec![area_of(el(300.0, 50.0, 160.0, 170.0, 0.0)), area_of(round_rect(380.0, -60.0, 500.0, 100.0, 30.0)), ear, leg(-320.0), leg(100.0), tail], [12.0, 25.0], [375.0, 95.0])
        }
        id if !DRAWN.contains(&id) => {
            // Umriss aus contours.rs; wohin das Loch kommt, sucht `board`
            let r = crate::boxpattern::thin(&crate::contours::contour(id, w).ok_or("small")?, 0.03);
            let r = r.into_iter().map(|q| [q[0] * 1000.0 / w, q[1] * 1000.0 / w]).collect();
            (r, vec![], [25.0, 25.0], [0.0; 2])
        }
        _ => {
            let tail = area_of(vec![[100.0, 0.0], [230.0, -80.0], [480.0, -230.0], [420.0, 0.0], [480.0, 230.0], [230.0, 80.0]]);
            (el(-130.0, 0.0, 370.0, 250.0, 0.0), vec![tail], [25.0, 60.0], [370.0, 0.0])
        }
    };
    let k = w / 1000.0;
    let small = |r: Vec<XY>| -> Vec<XY> { r.into_iter().map(|q| [q[0] * k, q[1] * k]).collect() };
    let body = small(body);
    let more: Vec<Multi> = more.into_iter().map(|m| m.into_iter().map(|p| p.into_iter().map(small).collect()).collect()).collect();
    let all = tidy(soften(&biggest(union(area_of(body.clone()), &more)?), round[0] * k, round[1] * k));
    Ok((all, body, [at[0] * k, at[1] * k]))
}
/// höchste Stelle, um die herum überall `need` Holz ist; bei zwei Ohren die linke
fn highest(ring: &[XY], need: f64) -> Option<XY> {
    let b = span(&area_of(ring.to_vec()));
    (0..=120).map(|i| b[3] - need - (b[3] - b[1]) * i as f64 / 120.0).find_map(|y| {
        (0..=120).map(|j| [b[0] + (b[2] - b[0]) * j as f64 / 120.0, y]).filter(|q| gap(ring, *q) >= need).min_by(|p, q| (p[0].abs(), p[0]).partial_cmp(&(q[0].abs(), q[0])).unwrap_or(std::cmp::Ordering::Equal))
    })
}
/// freie Strecke links und rechts von `cx` in einem Streifen von `y` bis `y + h`
fn free(ring: &[XY], cx: f64, y: f64, h: f64) -> Option<XY> {
    let n = ring.len();
    let mut r = [f64::MIN, f64::MAX];
    for k in 0..=12 {
        let q = [cx, y + h * k as f64 / 12.0];
        if gap(ring, q) <= 0.0 {
            return None;
        }
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            if (a[1] > q[1]) != (b[1] > q[1]) {
                let x = a[0] + (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]);
                if x < cx { r[0] = r[0].max(x) } else { r[1] = r[1].min(x) }
            }
        }
    }
    Some(r)
}
/// die breiteste Stelle, aber in der Mitte von links nach rechts (alle Bretter sind dort gleich)
fn centre(ring: &[XY]) -> (XY, f64) {
    let (q, r) = widest(ring);
    let b = crate::motifs::bounds(ring);
    ([(b[0] + b[2]) / 2.0, q[1]], r)
}
fn shrink(ring: &[XY], d: f64) -> Vec<XY> {
    let r = offset_polygon(ring, -d, 0.005).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).unwrap_or_default();
    if r.len() > 2 { tidy(r) } else { vec![] }
}

pub fn board(o: &Opts) -> Result<Board, String> {
    let round = o.shape == "round" || o.shape == "pizza";
    let (w, d) = (o.w, if round { o.w } else { o.d });
    if w.min(d) < 50.0 {
        return Err("small".into());
    }
    let mut hang = None;
    let mut hold: Option<[f64; 4]> = None;
    let grip = o.shape == "paddle" || o.shape == "pizza";
    let (hw, end) = (o.hw.min(0.7 * d), w / 2.0 + o.hl);
    // Fläche ohne Griff: nur dort liegen Rille, Mulden und meistens der Name
    let mut whole: Option<Vec<XY>> = None;
    let flat = match o.shape.as_str() {
        "rect" | "paddle" => round_rect(-w / 2.0, -d / 2.0, w / 2.0, d / 2.0, o.radius.min(0.499 * w.min(d))),
        "round" | "pizza" => circle([0.0; 2], w / 2.0),
        "oval" => ellipse(0.0, 0.0, w / 2.0, d / 2.0, 0.0, 180),
        id => {
            // Motive behalten ihre Form: die Breite gilt
            let (r, body, h) = figure(id, w)?;
            let b = span(&area_of(r.clone()));
            let (s, c) = (w / (b[2] - b[0]), [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
            let go = |q: XY| [(q[0] - c[0]) * s, (q[1] - c[1]) * s];
            let r = tidy(r.into_iter().map(go).collect());
            hang = if DRAWN.contains(&id) { Some(go(h)) } else { highest(&r, o.hang / 2.0 + 9.0) };
            whole = Some(r);
            tidy(body.into_iter().map(go).collect())
        }
    };
    let mut out = Board { area: area_of(whole.unwrap_or_else(|| flat.clone())), ..Default::default() };
    if grip {
        let neck = if round { (0.25 * w * w - 0.25 * hw * hw).max(0.0).sqrt() - 3.0 } else { w / 2.0 - 3.0 };
        let arm = area_of(round_rect(neck.min(end - hw), -hw / 2.0, end, hw / 2.0, 0.499 * hw));
        // eckiger Anfang im Brett, damit der Griff am Übergang seine volle Breite hat
        let root = rect(neck.min(end - hw), -hw / 2.0, end - hw / 2.0, hw / 2.0);
        let all = biggest(union(out.area.clone(), &[arm, root])?);
        out.area = area_of(tidy(soften(&all, 0.0, (0.5 * hw).min(0.35 * o.hl).min(0.4 * (d - hw)).max(o.tool / 2.0 + 0.1).max(2.0))));
        hang = Some([end - hw / 2.0, 0.0]);
        hold = Some([w / 2.0 + 0.3 * hw, -0.3 * hw, end - hw / 2.0 - o.hang / 2.0 - 0.18 * hw, 0.3 * hw]);
    } else if matches!(o.shape.as_str(), "rect" | "round" | "oval") {
        // in der Ecke oder oben, so nah am Rand wie die Rille es zulässt
        let m = o.hang / 2.0 + 9.0;
        hang = Some(if o.shape == "rect" { [-w / 2.0 + m.max(0.45 * o.radius), d / 2.0 - m.max(0.45 * o.radius)] } else { [0.0, d / 2.0 - m] });
    }
    let edge = biggest(out.area.clone());
    let b = span(&out.area);
    out.size = [b[2] - b[0], b[3] - b[1]];
    // --- Loch zum Aufhängen
    let mut keep: Vec<(XY, f64)> = vec![];
    if o.hang > 0.0 {
        match hang.filter(|h| gap(&edge, *h) >= o.hang / 2.0 + 5.0 && o.hang > o.tool * 1.02) {
            Some(h) => {
                out.area = cut(out.area, &[area_of(circle(h, o.hang / 2.0))])?;
                keep.push((h, o.hang / 2.0));
            }
            None => out.no_hang = true,
        }
    }
    // --- Saftrille gleich weit vom Rand
    out.gw = o.gw.max(o.tool).max(1.0);
    let mut inner = shrink(&flat, 6.0);
    if o.groove {
        // mit so wenig Luft neben dem Fräser räumt eine Tasche nichts mehr aus: dann fährt er nur auf der Mittellinie
        let once = o.tool > 0.0 && out.gw < o.tool * 1.25;
        if once {
            out.gw = o.tool;
        }
        let half = out.gw / 2.0;
        // Ecken innen mindestens 5 rund: so lässt sich die Rille auswischen
        let ring = |e: f64| {
            let m = shrink(&flat, e + half);
            if m.is_empty() || widest(&m).1 < half + 14.0 { None } else { Some(tidy(soften(&m, half + 5.0, half + 5.0))) }
        };
        let grow = |m: &[XY], d: f64| offset_polygon(m, d, 0.005).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())).map(tidy);
        // die Rille geht außen am Aufhängeloch vorbei nicht: sie rückt so weit hinein, bis das Loch draußen liegt
        let e = o.edge.max(4.0);
        let fits = |m: &Vec<XY>| keep.iter().all(|k| -gap(m, k.0) >= k.1 + half + 3.0);
        match (0..60).map(|k| e + 0.5 * k as f64).map(ring).take_while(Option::is_some).flatten().find(fits) {
            Some(m) => {
                if let (Some(a), Some(c)) = (grow(&m, half), grow(&m, -half)) {
                    inner = shrink(&c, 4.0);
                    out.groove = cut(area_of(a), &[area_of(c)])?;
                    out.path = once.then_some(m);
                }
            }
            None => out.no_groove = true,
        }
    }
    // --- Mulden: nebeneinander oben, der Name darunter
    if o.wells > 0 {
        let (r, n) = (o.well / 2.0, o.wells as f64);
        let pitch = o.well + 10.0;
        let (c, big) = if inner.is_empty() { ([0.0; 2], 0.0) } else { centre(&inner) };
        // so hoch wie möglich, sonst in die Mitte
        let row = |y: f64| -> Vec<XY> { (0..o.wells).map(|i| [c[0] + (i as f64 - (n - 1.0) / 2.0) * pitch, y]).collect() };
        let ok = |l: &[XY]| l.iter().all(|q| gap(&inner, *q) >= r + 2.0 && keep.iter().all(|k| (q[0] - k.0[0]).hypot(q[1] - k.0[1]) > r + k.1 + 6.0));
        let top = if inner.is_empty() { 0.0 } else { inner.iter().map(|q| q[1]).fold(f64::MIN, f64::max) };
        let found = (0..80).map(|k| row(top - r - 2.0 - (top - r - 2.0 - c[1]).max(0.0) * k as f64 / 79.0)).find(|l| big > 0.0 && ok(l));
        match found.filter(|_| o.well > o.tool * 1.05) {
            Some(l) => out.wells = l.into_iter().map(|q| (q, r)).collect(),
            None => out.no_wells = true,
        }
    }
    // --- Name
    out.text = match (&hold, o.place.as_str()) {
        (Some(h), "handle") if h[2] - h[0] > 15.0 => Some(*h),
        _ if inner.is_empty() => None,
        _ => {
            let low = inner.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
            // unter den Mulden
            let high = out.wells.iter().map(|q| q.0[1] - q.1 - 4.0).fold(inner.iter().map(|q| q[1]).fold(f64::MIN, f64::max), f64::min);
            let c = centre(&inner).0;
            let mid = o.place != "bottom";
            let h = (if mid { 0.3 } else { 0.17 }) * d.min(w);
            let h = h.min(0.9 * (high - low));
            // Felder dieser Höhe von unten nach oben, jedes so breit wie möglich
            let fields = |h: f64| -> Vec<[f64; 4]> {
                let at = |y: f64| -> Option<[f64; 4]> {
                    let f = free(&inner, c[0], y, h)?;
                    let half = 0.94 * (c[0] - f[0]).min(f[1] - c[0]);
                    (keep.iter().all(|k| k.0[1] + k.1 + 4.0 < y || k.0[1] - k.1 - 4.0 > y + h || (k.0[0] - c[0]).abs() - k.1 - 4.0 > half)).then_some([c[0] - half, y, c[0] + half, y + h])
                };
                (0..=60).map(|k| low + 1.0 + (high - low - h - 1.0).max(0.0) * k as f64 / 60.0).filter_map(at).collect()
            };
            let all = fields(h);
            let wide = all.iter().map(|b| b[2] - b[0]).fold(0.0, f64::max);
            let best = if mid { all.iter().min_by(|a, b| ((a[1] + a[3]) / 2.0 - c[1]).abs().total_cmp(&((b[1] + b[3]) / 2.0 - c[1]).abs())) } else { all.iter().find(|b| b[2] - b[0] > 0.66 * wide) };
            let ok = |b: &[f64; 4]| b[2] - b[0] > 15.0 && b[3] - b[1] > 4.0;
            // passt er dort nicht (unten im Herz unter einer Mulde), dann kleiner und da, wo am meisten Platz ist
            best.copied().filter(ok).or_else(|| [1.0, 0.7, 0.45].iter().find_map(|s| fields(s * h).into_iter().filter(ok).max_by(|a, b| (a[2] - a[0]).total_cmp(&(b[2] - b[0])))))
        }
    };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::thinnest;
    use crate::kit::inside;

    fn base(shape: &str) -> Opts {
        Opts { shape: shape.into(), w: 280.0, d: 190.0, radius: 18.0, hl: 110.0, hw: 45.0, hang: 12.0, groove: true, edge: 14.0, gw: 8.0, wells: 0, well: 46.0, place: "bottom".into(), tool: 0.0 }
    }

    #[test]
    fn every_board_keeps_its_wood() {
        for shape in SHAPES {
            for (k, tool, wells, place) in [(1.0, 0.0, 0, "bottom"), (1.0, 8.0, 1, "middle"), (1.6, 6.0, 2, "handle"), (0.75, 3.0, 1, "bottom"), (2.3, 6.0, 1, "middle"), (1.13, 0.0, 0, "handle")] {
                let mut o = base(shape);
                (o.w, o.d, o.tool, o.wells, o.place) = (o.w * k, o.d * k, tool, wells, place.into());
                let name = format!("{shape} {k} {tool}");
                let b = board(&o).unwrap();
                assert_eq!(b.area.len(), 1, "{name}");
                assert!(thinnest(&b.area).unwrap_or((99.0, [0.0; 2])).0 > 4.9, "{name}: {:?}", thinnest(&b.area));
                assert!(!b.no_groove, "{name}");
                // alles liegt auf dem Brett und lässt am Rand Holz stehen
                let whole = area_of(biggest(b.area.clone()));
                let r = biggest(whole.clone());
                for q in b.groove.iter().flatten().flatten() {
                    assert!(gap(&r, *q) > 3.9, "{name}: groove {q:?}");
                    assert!(inside(&b.area, q[0], q[1]), "{name}: groove over the hole {q:?}");
                }
                assert_eq!(b.groove.len(), 1, "{name}");
                assert_eq!(b.groove[0].len(), 2, "{name}");
                assert_eq!(b.path.is_some(), tool == 8.0, "{name}");
                for (c, rad) in &b.wells {
                    assert!(!inside(&b.groove, c[0] + rad, c[1]) && !inside(&b.groove, c[0], c[1] + rad), "{name}");
                    assert!(gap(&biggest(area_of(b.groove[0][1].clone())), *c) > *rad, "{name}");
                }
                assert!(b.wells.len() == wells || b.no_wells, "{name}");
                let t = b.text.unwrap_or_else(|| panic!("{name}: no room for the name"));
                for i in 0..=30 {
                    for j in 0..=6 {
                        let q = [t[0] + (t[2] - t[0]) * i as f64 / 30.0, t[1] + (t[3] - t[1]) * j as f64 / 6.0];
                        assert!(inside(&b.area, q[0], q[1]) && !inside(&b.groove, q[0], q[1]), "{name}: {q:?}");
                        assert!(b.wells.iter().all(|w| (w.0[0] - q[0]).hypot(w.0[1] - q[1]) > w.1), "{name}: {q:?}");
                    }
                }
            }
        }
        assert!(board(&Opts { w: 40.0, ..base("rect") }).is_err());
        assert!(board(&Opts { edge: 90.0, ..base("rect") }).unwrap().no_groove);
        assert!(board(&Opts { well: 190.0, wells: 1, ..base("rect") }).unwrap().no_wells);
    }

    /// von Hand: Rille 8 breit, 14 vom Rand: außen 252 × 162, innen 236 × 146, die Ecken innen 5 und außen 13 rund
    #[test]
    fn groove_by_hand() {
        let o = Opts { radius: 0.0, hang: 0.0, ..base("rect") };
        let b = board(&o).unwrap();
        let s = span(&b.groove);
        assert!((s[2] - s[0] - 252.0).abs() < 1e-6 && (s[3] - s[1] - 162.0).abs() < 1e-6, "{s:?}");
        assert!((crate::flatkit::material(&b.groove) - (252.0 * 162.0 - 236.0 * 146.0 - (4.0 - std::f64::consts::PI) * (169.0 - 25.0))).abs() < 1.0);
        assert!(b.path.is_none());
        // ein Fräser mit 8 mm fährt einmal auf der Mittellinie: 244 × 154
        let p = span(&area_of(board(&Opts { tool: 8.0, ..o.clone() }).unwrap().path.unwrap()));
        assert!((p[2] - p[0] - 244.0).abs() < 1e-6 && (p[3] - p[1] - 154.0).abs() < 1e-6, "{p:?}");
        // ein dickerer macht sie breiter
        assert_eq!(board(&Opts { tool: 12.0, ..o }).unwrap().gw, 12.0);
        // mit Griff: 280 + 110 lang
        assert!((board(&base("paddle")).unwrap().size[0] - 390.0).abs() < 0.05);
    }

    #[test]
    #[ignore = "zeichnet alle Bretter zum Anschauen"]
    fn draw() {
        let mut s = String::new();
        for (i, shape) in SHAPES.iter().enumerate() {
            let b = board(&Opts { wells: i % 2, ..base(shape) }).unwrap();
            assert!(!b.no_hang, "{shape}");
            let (x, y) = ((i % 3) as f64 * 420.0 + 150.0, (i / 3) as f64 * 330.0 + 170.0);
            let g = |r: &Vec<XY>| r.iter().map(|v| format!("{:.2},{:.2}", x + v[0], y - v[1])).collect::<Vec<_>>().join(" L");
            for (m, c) in [(&b.area, "#e7c793"), (&b.groove, "#b98a4e")] {
                let d: String = m.iter().flatten().map(|r| format!("M{}Z", g(r))).collect();
                s += &format!(r##"<path d="{d}" fill="{c}" fill-rule="evenodd" stroke="#333" stroke-width=".6"/>"##);
            }
            for (c, r) in &b.wells {
                s += &format!(r##"<path d="M{}Z" fill="#b98a4e" stroke="#333" stroke-width=".6"/>"##, g(&circle(*c, *r)));
            }
            if let Some(t) = b.text {
                s += &format!(r##"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="red"/>"##, x + t[0], y - t[3], t[2] - t[0], t[3] - t[1]);
            }
        }
        std::fs::write("look.svg", format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-5 -5 1280 1280"><rect x="-5" y="-5" width="1280" height="1280" fill="white"/>{s}</svg>"##)).unwrap();
    }
}
