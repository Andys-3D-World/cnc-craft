//! RANKHILFE: ein Rahmen mit einem Muster aus Stäben, an dem Pflanzen hochwachsen. „pot" = aus einem Stück mit Spießen für den
//! Topf, „cross" = zwei Platten über Kreuz gesteckt, „wall" = mit Schrauben und Abstandsringen vor die Wand.
//! Welt: x nach rechts, y nach hinten, z nach oben; bei z = 0 endet der Spieß oder beginnt die Platte.
use crate::flatkit::{area_of, circle, common, cut, filleted, rect, round_rect, span, sturdy, union, XY};
use crate::kit::{plate, Piece, Place, V3};
use crate::motifs::{bounds, gap, panel};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const KINDS: [&str; 3] = ["pot", "cross", "wall"];
/// eigene Formen, die Oberkanten aus motifs.rs und alle Figuren aus contours.rs
const OWN: [&str; 11] = ["arch", "circle", "heart", "leaf", "house", "drop", "flat", "gothic", "wave", "steps", "castle"];
pub const SHAPES: [&str; crate::contours::ALL.len() + 6] = crate::contours::join(&OWN, &["arch", "heart", "leaf", "house", "drop"]);
/// Figur, die ihre Proportionen behält (Katze, Stern …)
pub fn is_figure(shape: &str) -> bool {
    !OWN.contains(&shape)
}
pub const PATTERNS: [&str; 6] = ["grid", "diamond", "rays", "rings", "honey", "vein"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    pub shape: String,
    pub pattern: String,
    pub n: usize,
    pub w: f64,
    pub h: f64,
    /// Breite des Rahmens und der Stäbe innen, Abstand der Stäbe
    pub rim: f64,
    pub bar: f64,
    pub cell: f64,
    /// ein oder zwei Spieße und ihre Länge
    pub stakes: usize,
    pub stake: f64,
    /// Schild für einen Namen über der Erde (nur Topf)
    pub sign: bool,
    /// Ø der Schrauben und Abstand zur Wand
    pub screw: f64,
    pub away: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Trellis {
    pub pieces: Vec<Piece>,
    /// Feld für den Namen auf Teil 0
    pub text: Option<[f64; 4]>,
    pub size: V3,
    /// Abstandsringe je Schraube und der Abstand, den sie ergeben
    pub rings: usize,
    pub away: f64,
}

fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Umriss, unten in der Mitte bei (0, 0)
fn outline(id: &str, w: f64, h: f64) -> Vec<XY> {
    let fit = |p: Vec<XY>| {
        let b = bounds(&p);
        p.into_iter().map(|q| [((q[0] - b[0]) / (b[2] - b[0]) - 0.5) * w, (q[1] - b[1]) / (b[3] - b[1]) * h]).collect::<Vec<XY>>()
    };
    match id {
        "circle" => fit(circle([0.0; 2], 100.0)),
        "heart" => fit(crate::motifs::finer(&crate::boxpattern::tile("heart").unwrap_or_default(), 3)),
        // am breitesten im unteren Drittel, oben und unten spitz
        "leaf" => {
            let half: Vec<XY> = (0..=120).map(|i| i as f64 / 120.0).map(|s| [(PI * s.powf(0.62)).sin().max(0.0).powf(1.08), s]).collect();
            let mut p = half.clone();
            p.extend(half.iter().rev().skip(1).map(|q| [-q[0], q[1]]));
            p.pop();
            fit(p)
        }
        "drop" => fit((0..240).map(|i| 2.0 * PI * i as f64 / 240.0).map(|a| [a.sin() * (a / 2.0).sin().powf(1.2), a.cos()]).collect()),
        _ if is_figure(id) => crate::contours::stand(id, w, h).unwrap_or_else(|| panel(id, w, h)),
        _ => panel(id, w, h),
    }
}
fn stripe(a: XY, b: XY, w: f64) -> Multi {
    crate::flatkit::ribbon(&[a, b], w)
}
/// Stäbe über das Feld `b`; die Mitte x = 0 bleibt bei allen Mustern spiegelgleich
fn bars(o: &Opts, b: [f64; 4]) -> Vec<Multi> {
    let (w, h, d, c) = (b[2] - b[0], b[3] - b[1], o.bar, o.cell);
    let far = w.hypot(h);
    let mid = [0.0, (b[1] + b[3]) / 2.0];
    let mut out = vec![];
    match o.pattern.as_str() {
        "grid" => {
            let (nx, ny) = ((w / c).round().max(1.0), (h / c).round().max(1.0));
            // eine gerade Zahl Felder: ein Stab in der Mitte
            let nx = if nx as usize % 2 == 1 { nx + 1.0 } else { nx };
            out.extend((1..nx as usize).map(|i| b[0] + w * i as f64 / nx).map(|x| rect(x - d / 2.0, b[1], x + d / 2.0, b[3])));
            out.extend((1..ny as usize).map(|i| b[1] + h * i as f64 / ny).map(|y| rect(b[0], y - d / 2.0, b[2], y + d / 2.0)));
        }
        "diamond" => {
            let s = c * std::f64::consts::SQRT_2;
            let n = (far / s).ceil() as i64 + 1;
            for i in -n..=n {
                for k in [-1.0, 1.0] {
                    let x = i as f64 * s;
                    out.push(stripe([x - k * far, mid[1] - far], [x + k * far, mid[1] + far], d));
                }
            }
        }
        "rays" => {
            // Fächer von unten; oben sind die Stäbe etwa `cell` auseinander
            let foot = [0.0, b[1] - 0.05 * h];
            let n = ((0.9 * w.max(0.8 * h) / c).round() as i64).clamp(2, 14) / 2 * 2;
            let open = (0.62 * w / h).atan().clamp(0.4, 1.1);
            for i in 0..=n {
                let a = open * (2.0 * i as f64 / n as f64 - 1.0);
                out.push(stripe(foot, [foot[0] + 2.0 * far * a.sin(), foot[1] + 2.0 * far * a.cos()], d));
            }
            let m = (h / (1.6 * c)).round().max(1.0) as usize;
            for k in 1..=m {
                let r = 0.05 * h + h * k as f64 / (m as f64 + 1.0);
                out.push(crate::flatkit::ribbon(&(0..=60).map(|i| -1.5 + 3.0 * i as f64 / 60.0).map(|a: f64| [foot[0] + r * a.sin(), foot[1] + r * a.cos()]).collect::<Vec<_>>(), d));
            }
        }
        "rings" => {
            let r = w.min(h) / 2.0;
            let n = (far / 2.0 / c).ceil() as usize;
            for i in 1..=n {
                let q = i as f64 * c * 0.95;
                out.push(cut(area_of(circle(mid, q + d / 2.0)), &[area_of(circle(mid, (q - d / 2.0).max(0.1)))]).unwrap_or_default());
            }
            // Speichen halten die Ringe; vier oder sechs, eine senkrecht
            let k = if r > 2.5 * c { 6 } else { 4 };
            for i in 0..k {
                let a = PI * i as f64 / k as f64 * 2.0;
                out.push(stripe(mid, [mid[0] + far * a.sin(), mid[1] + far * a.cos()], d));
            }
        }
        "honey" => {
            // Sechsecke, die Schlüsselweite ist `cell`; die Stäbe bleiben dazwischen stehen
            let (r, dx, dy) = ((c - d) / 3f64.sqrt(), c, c * 3f64.sqrt() / 2.0);
            let (ni, nj) = ((w / dx).ceil() as i64 + 1, (h / dy).ceil() as i64 + 1);
            let mut holes = vec![];
            for j in -nj..=nj {
                for i in -ni..=ni {
                    let q = [mid[0] + (i as f64 + if j % 2 != 0 { 0.5 } else { 0.0 }) * dx, mid[1] + j as f64 * dy];
                    holes.push(area_of((0..6).map(|k| PI / 6.0 + PI / 3.0 * k as f64).map(|a| [q[0] + r * a.cos(), q[1] + r * a.sin()]).collect()));
                }
            }
            out.push(cut(rect(b[0], b[1], b[2], b[3]), &holes).unwrap_or_default());
        }
        _ => {
            // Blattadern: eine in der Mitte, die anderen schräg nach oben
            out.push(rect(-0.65 * d, b[1], 0.65 * d, b[3]));
            let n = (h / c).ceil() as i64 + 2;
            for i in -n..=n {
                for k in [-1.0, 1.0] {
                    let y = b[1] + (i as f64 + 0.3) * c;
                    out.push(crate::flatkit::ribbon(&(0..=20).map(|j| j as f64 / 20.0).map(|s| [k * s * 0.6 * w, y + (0.55 * s + 0.25 * s * s) * 0.6 * w]).collect::<Vec<_>>(), d));
                }
            }
        }
    }
    out
}

/// Ist die Figur links wie rechts, sollen es auch die Löcher sein: Von zwei kleinen, die zu nah beieinander liegen, füllt
/// `sturdy` nur eins. Hier kommt das zweite dazu
fn even(mut a: Multi, ring: &[XY], cell: f64) -> Multi {
    if ring.iter().any(|q| gap(ring, [-q[0], q[1]]).abs() > 0.15) {
        return a;
    }
    for p in &mut a {
        let all: Vec<[f64; 4]> = p.iter().map(|r| bounds(r)).collect();
        let twin = |b: [f64; 4]| all[1..].iter().any(|c| [b[0] + c[2], b[2] + c[0], b[1] - c[1], b[3] - c[3]].iter().all(|d| d.abs() < 1.5));
        let keep: Vec<bool> = p.iter().enumerate().map(|(i, r)| i == 0 || crate::polyoffset::polygon_area(r).abs() > 0.5 * cell * cell || twin(all[i])).collect();
        let mut k = keep.into_iter();
        p.retain(|_| k.next() == Some(true));
    }
    a
}
pub fn trellis(o: &Opts) -> Result<Trellis, String> {
    let ring = outline(&o.shape, o.w, o.h);
    // eine Figur füllt das Feld nicht immer ganz aus
    let (w, h, t) = if is_figure(&o.shape) { let b = bounds(&ring); (b[2] - b[0], b[3], o.t) } else { (o.w, o.h, o.t) };
    let (cross, wall) = (o.kind == "cross", o.kind == "wall");
    let web = (0.8 * o.bar).max(1.8);
    if o.rim < 3.0 || o.bar < 2.0 || w.min(h) < 6.0 * o.rim || o.cell < o.bar + 6.0 || o.tool > o.cell - o.bar {
        return small();
    }
    let body = area_of(ring.clone());
    let inner = crate::joints::offset_area(&body, -o.rim)?;
    let mut parts = vec![cut(body.clone(), &[inner.clone()])?];
    let net = crate::nameconnect::union_many(&bars(o, span(&inner)));
    parts.push(common(net, body.clone())?);
    // --- Pfosten in der Mitte, in den die andere Platte greift
    let post = t + o.play + 2.0 * (0.9 * t).max(5.0);
    if cross {
        if w < 3.0 * post {
            return small();
        }
        // eine spitze Form wird unten und oben so breit wie der Pfosten; beim Herz endet er in der Kerbe
        let mut top = h;
        while gap(&ring, [0.0, top]) < 0.0 && top > 0.5 * h {
            top -= 0.5;
        }
        let mut low = 0.0;
        while is_figure(&o.shape) && gap(&ring, [0.0, low]) < 0.0 && low < 0.4 * h {
            low += 0.5;
        }
        // über einer Kerbe (Stern) endet er im Rahmen, ohne Absatz
        low += if low > 0.0 { 0.3 * o.rim } else { 0.0 };
        parts.push(rect(-post / 2.0, low, post / 2.0, top));
    }
    // --- Augen für die Schrauben auf dem Rahmen
    let mut screws: Vec<XY> = vec![];
    if wall {
        let eye = o.screw / 2.0 + (1.2 * t).max(4.0);
        let mid = [0.0, h / 2.0];
        for a in [0.25, 0.75, 1.25, 1.75].map(|k| k * PI) {
            // von der Mitte schräg nach außen bis zur Mitte des Rahmens
            let u = [a.cos() * w, a.sin() * h];
            let l = u[0].hypot(u[1]);
            let mut s = 0.0;
            while s < l && gap(&ring, [mid[0] + u[0] / l * s, mid[1] + u[1] / l * s]) > eye.max(o.rim / 2.0) {
                s += 0.5;
            }
            let q = [mid[0] + u[0] / l * s, mid[1] + u[1] / l * s];
            screws.push(q);
            parts.push(area_of(circle(q, eye)));
        }
    }
    // Löcher unter einem Zehntel eines Felds sind nur Reste am Rand
    let mut a = sturdy(&crate::nameconnect::union_many(&parts), web, o.tool.max(3.0), 0.1 * o.cell * o.cell)?;
    if a.is_empty() {
        return small();
    }
    let mut out = Trellis::default();
    // --- Spieße: unter der tiefsten Stelle des Rahmens
    let sw = (1.3 * o.rim).max(2.2 * t).max(8.0);
    let n = if cross { 2 } else { o.stakes.clamp(1, 2) };
    let spread = match o.shape.as_str() {
        "circle" | "heart" | "leaf" | "drop" => 0.22 * w,
        k if is_figure(k) => 0.22 * w,
        _ => w / 2.0 - sw / 2.0,
    };
    let mut low = 0.0;
    if !wall {
        if o.stake < 2.5 * sw {
            return small();
        }
        let plate_h = if o.sign { (0.16 * w).clamp(14.0, 30.0) } else { 0.0 };
        let mut more = vec![];
        for x in if n == 1 { vec![0.0] } else { vec![-spread, spread] } {
            let mut y = 0.0;
            while gap(&ring, [x, y]) < 0.45 * o.rim && y < h / 2.0 {
                y += 0.5;
            }
            let foot = -plate_h - o.stake;
            more.push(area_of(filleted(&[([x - sw / 2.0, y], 0.0), ([x - sw / 2.0, foot + 1.6 * sw], 3.0), ([x, foot], 1.5), ([x + sw / 2.0, foot + 1.6 * sw], 3.0), ([x + sw / 2.0, y], 0.0)])));
        }
        if o.sign {
            let half = (0.36 * w).max(spread * (n - 1) as f64 + sw / 2.0 + 3.0);
            more.push(area_of(round_rect(-half, -plate_h, half, 0.0, 4.0)));
            // zum Rahmen darüber in der Mitte verbunden, auch wenn er dort rund ist
            more.push(rect(-sw / 2.0, -2.0, sw / 2.0, 0.6 * o.rim));
            let m = (0.14 * plate_h).max(2.5);
            out.text = Some([-half + 1.6 * m, -plate_h + m, half - 1.6 * m, -m]);
        }
        let all = union(a, &more)?;
        // die Ecken an den Spießen und schmale Spalten neben dem Schild
        a = sturdy(&all, web, o.tool.max(3.0), 0.1 * o.cell * o.cell)?;
        low = span(&a)[1];
    }
    a = even(a, &ring, o.cell);
    if cross {
        // die eine Platte bekommt den Schlitz von oben, die andere von unten
        let b = span(&common(a.clone(), rect(-post / 4.0, low - 1.0, post / 4.0, h + 1.0))?);
        let mid = (b[1] + b[3]) / 2.0;
        let s = (t + o.play) / 2.0;
        let slit = |up: bool| area_of(if up { crate::flatkit::slot(-s, mid - o.play / 2.0, s, h + 5.0, o.tool, [true, true, false, false]) } else { crate::flatkit::slot(-s, low - 5.0, s, mid + o.play / 2.0, o.tool, [false, false, true, true]) });
        let (p, q) = (plate(a.clone(), &[slit(true)])?, plate(a, &[slit(false)])?);
        out.pieces.push(Piece::new("trlOne", p, vec![Place::front([0.0, t / 2.0, -low])]));
        out.pieces.push(Piece::new("trlTwo", q, vec![Place::side([-t / 2.0, 0.0, -low])]));
        out.size = [w, w, h - low];
    } else if wall {
        let holes: Vec<Multi> = screws.iter().map(|q| area_of(circle(*q, o.screw / 2.0))).collect();
        out.rings = (o.away / t).round().max(1.0) as usize;
        out.away = out.rings as f64 * t;
        out.pieces.push(Piece::new("trlPanel", plate(a, &holes)?, vec![Place::front([0.0, 0.0, 0.0])]));
        let r = o.screw / 2.0 + (1.2 * t).max(4.0);
        let disc = plate(area_of(circle([0.0; 2], r)), &[area_of(circle([0.0; 2], o.screw / 2.0))])?;
        out.pieces.push(Piece::new("trlRing", disc, screws.iter().flat_map(|q| (1..=out.rings).map(move |i| Place::front([q[0], i as f64 * t, q[1]]))).collect()));
        out.size = [w, out.away + t, h];
    } else {
        let k = o.n.max(1);
        let wide = { let b = span(&a); b[2] - b[0] };
        out.pieces.push(Piece::new("trlPanel", a, (0..k).map(|i| Place::front([(i as f64 - (k - 1) as f64 / 2.0) * (wide + 25.0), t / 2.0, -low])).collect()));
        out.size = [wide, t, h - low];
    }
    if out.pieces.iter().any(|p| p.area.len() != 1) {
        return small();
    }
    Ok(out)
}

pub fn preset(kind: &str) -> Opts {
    let (shape, pattern, w, h, rim, bar, cell, stake, t) = match kind {
        "cross" => ("arch", "grid", 220.0, 480.0, 14.0, 9.0, 80.0, 120.0, 9.0),
        "wall" => ("arch", "diamond", 360.0, 560.0, 18.0, 10.0, 75.0, 0.0, 9.0),
        _ => ("circle", "rays", 150.0, 150.0, 7.0, 4.0, 26.0, 90.0, 4.0),
    };
    Opts { kind: kind.into(), shape: shape.into(), pattern: pattern.into(), n: 1, w, h, rim, bar, cell, stakes: 1, stake, sign: false, screw: 4.5, away: 27.0, t, play: 0.2, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{material, sheet, thinnest};
    use crate::kit::clash;

    #[test]
    fn every_trellis_holds() {
        let one = |i: usize, shape: &str, k: usize, pattern: &str, kind: &str| -> Result<(), String> {
            let d = preset(kind);
            let o = Opts { shape: shape.into(), pattern: pattern.into(), stakes: 1 + k % 2, sign: k % 2 == 0 && kind == "pot", n: 1 + i % 2, tool: if (i + k) % 2 == 0 { 0.0 } else { 0.7 * d.bar }, ..d };
            let m = trellis(&o)?;
            if let Some(c) = clash(&m.pieces, o.t, 0.03) {
                return Err(format!("{c:?}"));
            }
            for p in &m.pieces {
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                if p.area.len() != 1 || th.0 <= 0.6 * o.bar {
                    return Err(format!("{}: {th:?}", p.name));
                }
            }
            // mehr Luft als Holz: Die Pflanze soll hindurch
            // links wie rechts, wenn es die Figur auch ist: gleich viele kleine Löcher
            let q = outline(&o.shape, o.w, o.h);
            if q.iter().all(|p| gap(&q, [-p[0], p[1]]).abs() < 0.15) {
                let side = |s: f64| m.pieces[0].area[0][1..].iter().map(|r| bounds(r)).filter(|b| (b[0] + b[2]) * s > 2.0).count();
                if side(1.0) != side(-1.0) {
                    return Err(format!("{} holes left, {} right", side(-1.0), side(1.0)));
                }
            }
            let share = material(&m.pieces[0].area) / o.w / o.h;
            if pattern != "honey" && kind == "wall" && share > 0.55 {
                return Err(format!("{share}"));
            }
            let free = |b: [f64; 4]| [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].iter().all(|q| crate::kit::inside(&m.pieces[0].area, q[0], q[1]));
            if m.text.is_some_and(|b| !free(b)) {
                return Err(format!("{:?}", m.text));
            }
            Ok(())
        };
        let mut bad = vec![];
        for (i, shape) in SHAPES.into_iter().enumerate() {
            for (k, pattern) in PATTERNS.into_iter().enumerate() {
                let kind = KINDS[(i + k) % 3];
                bad.extend(one(i, shape, k, pattern, kind).err().map(|e| format!("{kind} {shape} {pattern}: {e}")));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    #[test]
    fn sizes_by_hand() {
        let m = trellis(&preset("pot")).unwrap();
        // der Kreis mit Strahlen hatte einen kleinen Schlitz nur rechts der Mitte
        let holes: Vec<f64> = m.pieces[0].area[0][1..].iter().map(|r| bounds(r)).map(|b| b[0] + b[2]).collect();
        assert!(holes.iter().all(|x| x.abs() < 1.0 || holes.iter().any(|y| (x + y).abs() < 1.0)), "{holes:?}");
        assert!((m.size[2] - 237.0).abs() < 3.0 && (m.size[0] - 150.0).abs() < 0.1, "{:?}", m.size);
        // Wand: 27 mm Abstand aus 9 mm Platte: drei Ringe je Schraube, vier Schrauben
        let m = trellis(&preset("wall")).unwrap();
        assert_eq!((m.rings, m.away, m.pieces[1].at.len()), (3, 27.0, 12));
        // über Kreuz: vier Spieße, beide Platten gleich groß
        let m = trellis(&preset("cross")).unwrap();
        assert!((material(&m.pieces[0].area) - material(&m.pieces[1].area)).abs() < 0.03 * material(&m.pieces[0].area));
        assert!(trellis(&Opts { cell: 6.0, ..preset("pot") }).is_err() && trellis(&Opts { stake: 10.0, ..preset("pot") }).is_err());
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut l = vec![];
        for (i, s) in SHAPES.into_iter().enumerate() {
            l.extend(trellis(&Opts { shape: s.into(), pattern: PATTERNS[i % 6].into(), sign: i % 2 == 0, stakes: 1 + i % 2, h: if i % 3 == 0 { 210.0 } else { 150.0 }, ..preset("pot") }).unwrap().pieces);
        }
        l.extend(trellis(&preset("cross")).unwrap().pieces);
        l.extend(trellis(&preset("wall")).unwrap().pieces);
        for (i, s) in SHAPES.into_iter().enumerate() {
            l.extend(trellis(&Opts { shape: s.into(), pattern: PATTERNS[(i + 3) % 6].into(), ..preset("pot") }).unwrap().pieces);
            l.extend(trellis(&Opts { shape: s.into(), pattern: PATTERNS[(i + 1) % 6].into(), ..preset("cross") }).unwrap().pieces.into_iter().take(1));
            l.extend(trellis(&Opts { shape: s.into(), pattern: PATTERNS[(i + 2) % 6].into(), ..preset("wall") }).unwrap().pieces.into_iter().take(1));
        }
        sheet("look.svg", &l.into_iter().map(|p| (p.area, p.marks)).collect::<Vec<_>>());
    }
}
