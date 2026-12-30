//! LOCHMUSTER FÜR KISTEN-PLATTEN (Box-Generator): kleine Formen als Löcher in einem versetzten Raster über Deckel und
//! Wände, auf Wunsch ein großes Motiv in der Mitte. Alle Formen selbst gezeichnet (oder aus seasonshapes.rs), je Form
//! nur der äußere Umriss – so fällt beim Schneiden nichts heraus, was stehen bleiben soll.
//! Abstände: jede Form passt in einen Kreis mit Ø `size`, Mitte zu Mitte mindestens `size + web` – dazwischen bleibt
//! immer ein Steg von mindestens `web`. Vom Rand (Zinken) bleiben 2 × Stärke + Steg frei, von vorhandenen Löchern
//! (Scharnier, Griff, Schlitze) ein Steg; Schlitze sperren ihre ganze Spalte bzw. Reihe (dort liegt eine Platte an).
use crate::boxgen::{Panel, Pt2};
use crate::nameconnect::union_many;
use crate::polyclip::{self, Multi, Op};
use crate::seasonshapes::{self as ss, poly, stroke};
use std::f64::consts::PI;

type XY = [f64; 2];

/// Themen: (Kennung, Formen im Wechsel, großes Motiv in der Mitte). Texte `box.pat.<Kennung>`. Kennungen werden
/// gespeichert – nie umbenennen. Zuerst die `FIGURES` Themen mit Bildern, danach die geometrischen Muster
pub const THEMES: [(&str, &[&str], &str); 49] = [
    ("love", &["heart"], "heart"),
    ("clover", &["clover"], "heart"),
    ("winter", &["snowflake"], "snowflake"),
    ("christmas", &["star", "tree"], "tree"),
    ("spring", &["flower", "butterfly"], "butterfly"),
    ("easter", &["egg", "bunny"], "bunny"),
    ("summer", &["sun"], "sun"),
    ("sea", &["fish", "shell"], "shell"),
    ("autumn", &["leaf", "acorn"], "leaf"),
    ("halloween", &["bat", "pumpkin"], "pumpkin"),
    ("birthday", &["balloon", "star"], "balloon"),
    ("night", &["moon", "star"], "moon"),
    ("forest", &["mushroom", "tree"], "mushroom"),
    ("pets", &["bone", "dog"], "dog"),
    ("cats", &["cat", "fish"], "cat"),
    ("farm", &["pig", "duck"], "pig"),
    ("woodland", &["fox", "owl"], "fox"),
    ("zoo", &["monkey", "frog", "bear"], "bear"),
    ("polar", &["penguin", "snowflake"], "penguin"),
    ("ocean", &["whale", "starfish"], "whale"),
    ("dinos", &["dino", "egg"], "dino"),
    ("tulips", &["tulip"], "tulip"),
    ("fruit", &["strawberry", "pear", "apple"], "apple"),
    ("sweets", &["cupcake", "icecream", "popsicle"], "cupcake"),
    ("kitchen", &["chefhat", "pot"], "chefhat"),
    ("cars", &["car", "truck"], "car"),
    ("space", &["rocket", "star", "planet"], "rocket"),
    ("music", &["notes"], "notes"),
    ("sport", &["trophy", "medal"], "trophy"),
    ("games", &["gamepad", "dice"], "gamepad"),
    ("workshop", &["cog", "hexagon"], "cog"),
    ("knights", &["crown", "shield"], "crown"),
    ("gems", &["gem", "spark"], "gem"),
    ("weather", &["cloud", "drop"], "cloud"),
    ("baby", &["babybottle", "bear"], "babybottle"),
    ("campfire", &["flame", "tree"], "flame"),
    ("ghosts", &["ghost", "witchhat"], "ghost"),
    ("presents", &["gift", "bauble", "bell"], "gift"),
    ("lilies", &["lily"], "lily"),
    ("circles", &["circle"], "circle"),
    ("honeycomb", &["hex"], "hex"),
    ("diamonds", &["diamond"], "diamond"),
    ("trigons", &["triangle", "tridown"], "triangle"),
    ("squares", &["square"], "square"),
    ("plus", &["plus"], "plus"),
    ("drops", &["drop"], "drop"),
    ("rosettes", &["badge"], "badge"),
    ("lenses", &["lens"], "lens"),
    ("sparkles", &["spark", "circle"], "spark"),
];
/// so viele Themen vom Anfang zeigen etwas, der Rest sind geometrische Muster
pub const FIGURES: usize = 39;
/// nur die Kennungen, in derselben Reihenfolge
pub const IDS: [&str; THEMES.len()] = {
    let mut l = [""; THEMES.len()];
    let mut i = 0;
    while i < l.len() {
        l[i] = THEMES[i].0;
        i += 1;
    }
    l
};
/// Auswahlliste eines Generators: erst seine eigenen Werte (`none` …), dahinter so viele Themen, wie hineinpassen
pub const fn list<const N: usize>(first: &[&'static str]) -> [&'static str; N] {
    let mut l = [""; N];
    let mut i = 0;
    while i < N {
        l[i] = if i < first.len() { first[i] } else { IDS[i - first.len()] };
        i += 1;
    }
    l
}

pub fn theme(id: &str) -> Option<(&'static [&'static str], &'static str)> {
    THEMES.iter().find(|t| t.0 == id).map(|t| (t.1, t.2))
}

fn circ(cx: f64, cy: f64, r: f64) -> Multi {
    poly(&ss::ellipse(cx, cy, r, r, 0.0, 48))
}
fn ngon(n: usize, r: f64, rot: f64) -> Multi {
    poly(&(0..n).map(|i| {
        let a = rot + i as f64 * 2.0 * PI / n as f64;
        [r * a.cos(), r * a.sin()]
    }).collect::<Vec<_>>())
}

/// Rohform (beliebige Größe, Y nach oben)
fn raw(id: &str) -> Option<Multi> {
    Some(match id {
        "heart" => poly(&(0..96).map(|i| {
            let t = i as f64 / 96.0 * 2.0 * PI;
            [16.0 * t.sin().powi(3), 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos()]
        }).collect::<Vec<_>>()),
        "clover" => union_many(&[circ(0.24, 0.0, 0.25), circ(-0.24, 0.0, 0.25), circ(0.0, 0.24, 0.25), circ(0.0, -0.24, 0.25), circ(0.0, 0.0, 0.2)]),
        "star" => poly(&ss::star_points(0.0, 0.0, 5, 0.5, 0.22)),
        "snowflake" => {
            let mut parts = vec![ngon(6, 0.14, 0.0)];
            for k in 0..6 {
                let a = PI / 2.0 + k as f64 * PI / 3.0;
                let p = |r: f64, da: f64| [r * (a + da).cos(), r * (a + da).sin()];
                parts.push(stroke([0.0, 0.0], p(0.46, 0.0), 0.1));
                let m = p(0.27, 0.0);
                parts.push(stroke(m, [m[0] + 0.14 * (a + 0.8).cos(), m[1] + 0.14 * (a + 0.8).sin()], 0.08));
                parts.push(stroke(m, [m[0] + 0.14 * (a - 0.8).cos(), m[1] + 0.14 * (a - 0.8).sin()], 0.08));
            }
            union_many(&parts)
        }
        "tree" => union_many(&[
            poly(&[[0.0, 0.5], [0.22, 0.2], [-0.22, 0.2]]),
            poly(&[[0.0, 0.32], [0.3, -0.05], [-0.3, -0.05]]),
            poly(&[[0.0, 0.12], [0.38, -0.32], [-0.38, -0.32]]),
            poly(&[[-0.07, -0.3], [0.07, -0.3], [0.07, -0.5], [-0.07, -0.5]]),
        ]),
        "bell" => union_many(&[
            circ(0.0, 0.12, 0.27),
            poly(&[[-0.27, 0.12], [0.27, 0.12], [0.4, -0.3], [-0.4, -0.3]]),
            circ(0.0, -0.36, 0.09),
            circ(0.0, 0.42, 0.07),
        ]),
        "moon" => polyclip::run(Op::Difference, &[circ(0.0, 0.0, 0.45), circ(0.2, 0.12, 0.36)]).ok()?,
        "balloon" => union_many(&[poly(&ss::ellipse(0.0, 0.1, 0.3, 0.38, 0.0, 48)), poly(&[[0.0, -0.3], [0.08, -0.42], [-0.08, -0.42]])]),
        "fish" => union_many(&[poly(&ss::ellipse(-0.08, 0.0, 0.34, 0.2, 0.0, 48)), poly(&[[0.18, 0.0], [0.46, 0.2], [0.46, -0.2]])]),
        "circle" => circ(0.0, 0.0, 0.5),
        "hex" => ngon(6, 0.5, PI / 6.0),
        "diamond" => poly(&[[0.0, 0.5], [0.33, 0.0], [0.0, -0.5], [-0.33, 0.0]]),
        "bone" => union_many(&[poly(&[[-0.3, -0.085], [0.3, -0.085], [0.3, 0.085], [-0.3, 0.085]]), circ(-0.34, 0.1, 0.13), circ(-0.34, -0.1, 0.13), circ(0.34, 0.1, 0.13), circ(0.34, -0.1, 0.13)]),
        // zwei Achtelnoten mit dickem Balken
        "notes" => union_many(&[
            poly(&ss::ellipse(-0.25, -0.3, 0.17, 0.13, 0.35, 32)),
            poly(&ss::ellipse(0.25, -0.22, 0.17, 0.13, 0.35, 32)),
            poly(&[[-0.2, -0.3], [-0.09, -0.3], [-0.09, 0.3], [-0.2, 0.3]]),
            poly(&[[0.3, -0.22], [0.41, -0.22], [0.41, 0.4], [0.3, 0.4]]),
            poly(&[[-0.2, 0.14], [0.41, 0.22], [0.41, 0.42], [-0.2, 0.34]]),
        ]),
        "triangle" => ngon(3, 0.5, PI / 2.0),
        "tridown" => ngon(3, 0.5, -PI / 2.0),
        "square" => ngon(4, 0.5, PI / 4.0),
        "plus" => union_many(&[poly(&[[-0.15, -0.46], [0.15, -0.46], [0.15, 0.46], [-0.15, 0.46]]), poly(&[[-0.46, -0.15], [0.46, -0.15], [0.46, 0.15], [-0.46, 0.15]])]),
        "lens" => polyclip::run(Op::Intersection, &[circ(-0.3, 0.0, 0.583), circ(0.3, 0.0, 0.583)]).ok()?,
        // Funkeln: vier Spitzen mit runden Buchten
        "spark" => poly(&(0..64).map(|i| 2.0 * PI * i as f64 / 64.0).map(|a| [0.5 * a.cos().signum() * a.cos().abs().powf(2.4), 0.5 * a.sin().signum() * a.sin().abs().powf(2.4)]).collect::<Vec<_>>()),
        "egg" | "bunny" | "pumpkin" | "bat" | "flower" | "butterfly" | "sun" | "shell" | "leaf" | "acorn" | "mushroom" => ss::season_outline(id)?,
        _ => {
            // die übrigen Formen: ein großer Umriss (kräftiger) oder die Außenlinie eines Symbols
            let ring = match crate::contours::contour(id, 1.0) {
                Some(r) => r,
                None => crate::symbols::area(id).into_iter().next()?.into_iter().next()?.into_iter().map(|q| [q[0] / 100.0, q[1] / 100.0]).collect::<Vec<XY>>(),
            };
            vec![vec![thin(&ring, 0.0016)]]
        }
    })
}
/// weniger Punkte: alles, was höchstens `tol` neben der Linie liegt, fällt weg (Douglas-Peucker, geschlossener Ring)
pub fn thin(ring: &[XY], tol: f64) -> Vec<XY> {
    fn part(p: &[XY], tol: f64, out: &mut Vec<XY>) {
        let (a, b) = (p[0], p[p.len() - 1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let off = |q: &XY| if l > 1e-12 { ((b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])).abs() / l } else { (q[0] - a[0]).hypot(q[1] - a[1]) };
        let far = p.iter().enumerate().skip(1).take(p.len().saturating_sub(2)).map(|(i, q)| (i, off(q))).max_by(|x, y| x.1.total_cmp(&y.1));
        match far {
            Some((i, d)) if d > tol => {
                part(&p[..=i], tol, out);
                part(&p[i..], tol, out);
            }
            _ => out.push(a),
        }
    }
    let Some(&first) = ring.first() else { return vec![] };
    let far = (0..ring.len()).max_by(|a, b| { let d = |i: usize| (ring[i][0] - first[0]).hypot(ring[i][1] - first[1]); d(*a).total_cmp(&d(*b)) }).unwrap_or(0);
    let mut out = vec![];
    if far > 0 {
        part(&ring[..=far], tol, &mut out);
        part(&ring[far..].iter().copied().chain([first]).collect::<Vec<_>>(), tol, &mut out);
    }
    out
}

fn ring_area(r: &[XY]) -> f64 {
    (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>().abs() / 2.0
}

/// Umriss einer Form: nur der äußere Ring der größten Fläche, um die Mitte des Umrisses, passt in einen Kreis mit Ø 1
pub fn tile(id: &str) -> Option<Vec<XY>> {
    norm_outer(&raw(id)?)
}

/// eigenes Bild (Konturen aus einer SVG-Datei, y nach oben): alles vereinigt, davon der äußere Umriss des größten
/// Stücks (innere Löcher fallen weg – sie würden beim Schneiden herausfallen). Dazu die Zahl der Stücke, damit das
/// Fenster sagen kann, dass nur das größte genommen wurde. Höchstens 400 Punkte
pub fn own_tile(rings: &[Vec<XY>]) -> Option<(Vec<XY>, usize)> {
    let parts: Vec<Multi> = rings.iter().filter(|r| r.len() >= 3 && ring_area(r) > 0.0).map(|r| poly(r)).collect();
    if parts.is_empty() {
        return None;
    }
    let all = parts.iter().skip(1).try_fold(parts[0].clone(), |acc, p| polyclip::run(Op::Union, &[acc, p.clone()])).ok()?;
    let pieces = all.iter().filter(|p| p.first().is_some_and(|r| ring_area(r) > 0.0)).count();
    let mut ring = norm_outer(&all)?;
    let k = ring.len().div_ceil(400);
    if k > 1 {
        ring = ring.iter().step_by(k).copied().collect();
    }
    Some((ring, pieces))
}

/// äußerer Ring der größten Fläche, mittig und auf einen Kreis mit Ø 1 gebracht
fn norm_outer(m: &Multi) -> Option<Vec<XY>> {
    let mut ring = m.iter().filter_map(|p| p.first()).max_by(|a, b| ring_area(a).total_cmp(&ring_area(b)))?.clone();
    if ring.len() > 1 && ring[0] == ring[ring.len() - 1] {
        ring.pop();
    }
    if ring.len() < 3 {
        return None;
    }
    let b = ring.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])]);
    let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let r = ring.iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(0.0, f64::max);
    if !(r > 0.0) {
        return None;
    }
    Some(ring.iter().map(|q| [(q[0] - c[0]) / (2.0 * r), (q[1] - c[1]) / (2.0 * r)]).collect())
}

/// Abstand eines Punktes von einer Strecke
fn seg_dist(a: Pt2, b: Pt2, x: f64, y: f64) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((x - a.x) * dx + (y - a.y) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (a.x + t * dx - x).hypot(a.y + t * dy - y)
}

fn inside(pts: &[Pt2], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + n - 1) % n]);
        if (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x {
            c = !c;
        }
    }
    c
}

/// Löcher für eine Platte (in deren Maßen). `shapes`: Formen aus `tile`/`own_tile` (Ø 1), im Wechsel gesetzt.
/// `flip`: Platte steht auf dem Kopf (Formen sonst verkehrt herum). `keep`: so hoch bleibt ein Streifen quer durch
/// die Mitte frei (für eine Gravur); dann gibt es kein großes Motiv
pub fn fill(pn: &Panel, t: f64, size: f64, web: f64, shapes: &[Vec<XY>], centre: Option<&[XY]>, flip: bool, keep: Option<f64>) -> Vec<Vec<Pt2>> {
    if shapes.is_empty() || !(size > 0.0) || !(web > 0.0) || pn.pts.len() < 3 {
        return vec![];
    }
    let m = 2.0 * t + web;
    let b = pn.pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
    let (ax0, ay0, ax1, ay1) = (b[0] + m, b[1] + m, b[2] - m, b[3] - m);
    if ax1 - ax0 < size || ay1 - ay0 < size {
        return vec![];
    }
    // Hindernisse: Rechtecke der vorhandenen Löcher (Schlitze über die ganze Spalte/Reihe), Ecken des Umrisses im Feld
    let mut boxes: Vec<[f64; 4]> = vec![];
    for h in pn.holes.iter().flatten() {
        let hb = h.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.x), b[1].min(q.y), b[2].max(q.x), b[3].max(q.y)]);
        let (w, hh) = (hb[2] - hb[0], hb[3] - hb[1]);
        let slot = w.min(hh) <= 1.5 * t && w.max(hh) > 2.0 * w.min(hh);
        boxes.push(match slot {
            true if hh > w => [hb[0], b[1], hb[2], b[3]],
            true => [b[0], hb[1], b[2], hb[3]],
            false => hb,
        });
    }
    if let Some(k) = keep.filter(|k| *k > 0.0) {
        let cy = (b[1] + b[3]) / 2.0;
        boxes.push([b[0], cy - k / 2.0, b[2], cy + k / 2.0]);
    }
    let corners: Vec<XY> = pn.pts.iter().filter(|q| q.x > ax0 && q.x < ax1 && q.y > ay0 && q.y < ay1).map(|q| [q.x, q.y]).collect();
    let free = |x: f64, y: f64, r: f64| -> bool {
        inside(&pn.pts, x, y)
            && boxes.iter().all(|h| {
                let dx = (h[0] - x).max(x - h[2]).max(0.0);
                let dy = (h[1] - y).max(y - h[3]).max(0.0);
                dx.hypot(dy) >= r + web
            })
            && corners.iter().all(|q| (q[0] - x).hypot(q[1] - y) >= r + web)
    };
    let place = |s: &Vec<XY>, x: f64, y: f64, d: f64| -> Vec<Pt2> {
        let k = if flip { -1.0 } else { 1.0 };
        s.iter().map(|q| Pt2 { x: x + d * q[0] * k, y: y + d * q[1] * k }).collect()
    };
    let (cx, cy) = ((ax0 + ax1) / 2.0, (ay0 + ay1) / 2.0);
    let mut out = vec![];
    // großes Motiv: 70 % der kürzeren Seite des Feldes, nur wenn dort nichts im Weg ist; die kleinen Formen
    // halten Abstand zu seinem Umriss (nicht zu einem Kreis drumherum – sonst bleibt viel Fläche leer)
    let mut big: Vec<Pt2> = vec![];
    if let Some(c) = centre {
        let d = 0.7 * (ax1 - ax0).min(ay1 - ay0);
        if d >= 2.0 * size && free(cx, cy, d / 2.0) {
            big = place(&c.to_vec(), cx, cy, d);
            out.push(big.clone());
        }
    }
    let clear_of_big = |x: f64, y: f64, r: f64| -> bool {
        if big.is_empty() {
            return true;
        }
        if inside(&big, x, y) {
            return false;
        }
        let n = big.len();
        (0..n).all(|i| seg_dist(big[i], big[(i + 1) % n], x, y) >= r + web)
    };
    let p = size + web;
    let rs = p * 3f64.sqrt() / 2.0;
    let (ni, nj) = (((ax1 - ax0) / p).ceil() as i64 + 1, ((ay1 - ay0) / rs).ceil() as i64 + 1);
    let r = size / 2.0;
    for j in -nj..=nj {
        for i in -ni..=ni {
            let x = cx + i as f64 * p + if j.rem_euclid(2) == 1 { p / 2.0 } else { 0.0 };
            let y = cy + j as f64 * rs;
            if x - r < ax0 || x + r > ax1 || y - r < ay0 || y + r > ay1 {
                continue;
            }
            if !clear_of_big(x, y, r) {
                continue;
            }
            if !free(x, y, r) {
                continue;
            }
            out.push(place(&shapes[(i + j).rem_euclid(shapes.len() as i64) as usize], x, y, size));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes(ids: &[&str]) -> Vec<Vec<XY>> {
        ids.iter().filter_map(|i| tile(i)).collect()
    }

    /// an own picture: the pieces are joined, only the outline of the biggest piece is kept (holes inside drop
    /// out), centred and scaled to the circle of diameter 1
    #[test]
    fn own_picture_becomes_one_outline() {
        let sq = |x: f64, y: f64, a: f64| vec![[x, y], [x + a, y], [x + a, y + a], [x, y + a]];
        // two overlapping squares (one piece) with a hole inside, plus a small separate square
        let (ring, pieces) = own_tile(&[sq(100.0, 100.0, 40.0), sq(130.0, 100.0, 40.0), sq(110.0, 110.0, 10.0), sq(300.0, 300.0, 5.0)]).unwrap();
        assert_eq!(pieces, 2);
        assert!(ring.iter().all(|q| q[0].hypot(q[1]) <= 0.5 + 1e-9));
        let w = ring.iter().map(|q| q[0]).fold(f64::MIN, f64::max) - ring.iter().map(|q| q[0]).fold(f64::MAX, f64::min);
        let h = ring.iter().map(|q| q[1]).fold(f64::MIN, f64::max) - ring.iter().map(|q| q[1]).fold(f64::MAX, f64::min);
        assert!((w / h - 70.0 / 40.0).abs() < 1e-6, "{w} {h}");
        assert!((ring_area(&ring) - w * h).abs() < 1e-6, "the inner hole must not cut into the outline");
        // nothing usable
        assert!(own_tile(&[]).is_none());
        assert!(own_tile(&[vec![[0.0, 0.0], [1.0, 1.0]]]).is_none());
        // many points are thinned out
        let round: Vec<[f64; 2]> = (0..2000).map(|i| { let a = i as f64 / 2000.0 * 6.283185307179586; [a.cos(), a.sin()] }).collect();
        assert!(own_tile(&[round]).unwrap().0.len() <= 400);
    }

    fn rect_panel(w: f64, h: f64) -> Panel {
        Panel { name: "top".into(), w, h, pts: vec![Pt2 { x: 0.0, y: 0.0 }, Pt2 { x: w, y: 0.0 }, Pt2 { x: w, y: h }, Pt2 { x: 0.0, y: h }], holes: None, lines: None, at: None, wrap: None }
    }

    /// every shape of every theme exists, is one simple ring and fits the circle of diameter 1 around (0, 0)
    #[test]
    fn every_theme_shape_fits_the_unit_circle() {
        for (id, tiles, centre) in THEMES {
            for s in tiles.iter().chain([&centre]) {
                let r = tile(s).unwrap_or_else(|| panic!("{id}: {s}"));
                assert!(r.len() >= 3, "{s}");
                assert!(r.iter().all(|q| q[0].hypot(q[1]) <= 0.5 + 1e-9), "{s}");
                let area = (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>().abs() / 2.0;
                assert!(area > 0.08, "{s}: area {area}");
            }
        }
    }

    /// holes stay inside the free field, keep a web between each other and stay clear of an existing hole
    #[test]
    fn holes_keep_their_web_and_avoid_what_is_there() {
        let (t, size, web) = (3.0, 10.0, 3.0);
        let mut pn = rect_panel(200.0, 120.0);
        pn.holes = Some(vec![vec![Pt2 { x: 20.0, y: 50.0 }, Pt2 { x: 40.0, y: 50.0 }, Pt2 { x: 40.0, y: 70.0 }, Pt2 { x: 20.0, y: 70.0 }]]);
        let hs = fill(&pn, t, size, web, &shapes(&["heart", "star"]), None, false, None);
        assert!(hs.len() > 40, "{}", hs.len());
        let m = 2.0 * t + web;
        let mid = |h: &Vec<Pt2>| { let n = h.len() as f64; [h.iter().map(|q| q.x).sum::<f64>() / n, h.iter().map(|q| q.y).sum::<f64>() / n] };
        for h in &hs {
            for q in h {
                assert!(q.x >= m - 1e-6 && q.x <= 200.0 - m + 1e-6 && q.y >= m - 1e-6 && q.y <= 120.0 - m + 1e-6);
                let dx = (20.0 - q.x).max(q.x - 40.0).max(0.0);
                let dy = (50.0 - q.y).max(q.y - 70.0).max(0.0);
                assert!(dx.hypot(dy) >= web - 1e-6, "too close to the existing hole");
            }
        }
        // no two shapes come closer than the web (each fits a circle of Ø size around its grid point)
        let pts: Vec<[f64; 2]> = hs.iter().map(mid).collect();
        for a in 0..hs.len() {
            for b in a + 1..hs.len() {
                for q in &hs[a] {
                    for r in &hs[b] {
                        assert!((q.x - r.x).hypot(q.y - r.y) >= web - 0.01, "{:?} {:?}", pts[a], pts[b]);
                    }
                }
            }
        }
        // centre motif: one big hole in the middle, the small ones keep away from it
        let with = fill(&rect_panel(200.0, 120.0), t, size, web, &shapes(&["heart"]), tile("heart").as_deref(), false, None);
        let big = with.iter().map(|h| h.iter().map(|q| q.x).fold(f64::MIN, f64::max) - h.iter().map(|q| q.x).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
        assert!(big > 50.0, "{big}");
        let bi = with.iter().position(|h| h.len() > 50 && h.iter().map(|q| q.x).fold(f64::MIN, f64::max) - h.iter().map(|q| q.x).fold(f64::MAX, f64::min) > 50.0).unwrap();
        for (k, h) in with.iter().enumerate().filter(|(k, _)| *k != bi) {
            for q in h {
                let n = with[bi].len();
                let d = (0..n).map(|i| seg_dist(with[bi][i], with[bi][(i + 1) % n], q.x, q.y)).fold(f64::MAX, f64::min);
                assert!(d >= web - 0.01 && !inside(&with[bi], q.x, q.y), "shape {k} touches the big motif");
            }
        }
        // the small shapes fill closer around the outline than a circle would allow
        assert!(with.len() > hs.len() / 2, "{} vs {}", with.len(), hs.len());
        // a band kept free for an engraving: no hole reaches into it (plus the web), and no big motif
        let kept = fill(&rect_panel(200.0, 120.0), t, size, web, &shapes(&["heart"]), tile("heart").as_deref(), false, Some(20.0));
        assert!(kept.len() > 30);
        for h in &kept {
            assert!(h.iter().all(|q| q.y <= 50.0 - web + 1e-6) || h.iter().all(|q| q.y >= 70.0 + web - 1e-6), "a hole reaches into the band");
        }
        // a panel too small for one shape gets nothing
        assert!(fill(&rect_panel(20.0, 20.0), t, size, web, &shapes(&["heart"]), None, false, None).is_empty());
    }
}
