//! ZWEI WEITERE WINDSPIELE: eine Spirale aus einer Platte, die sich beim Aufhängen nach unten zieht, und ein Klangspiel aus gekauften
//! Rohren: Scheibe oben, Klöppel in der Mitte und ein Segel für den Wind.
//!
//! Rohr, das an zwei Stellen frei schwingt: Tonhöhe ~ 1 / Länge², also Länge = längstes Rohr / √(Verhältnis der Töne). Aufgehängt wird es
//! dort, wo es im Grundton still steht: 22,4 % der Länge vom Ende.
//! Welt: x nach rechts, y nach hinten, z nach oben; die Unterseite der oberen Scheibe liegt bei z = 0, alles andere hängt darunter.
use crate::flatkit::{area_of, circle, filleted, ribbon, union, XY};
use crate::kit::{plate, Piece, Place};
use crate::motifs::{gap, put};
use std::f64::consts::PI;

/// Verhältnis der Töne zum tiefsten: fünf Töne in Dur und in Moll, die immer zusammenpassen; "same" = alle Rohre gleich lang
pub const SCALES: [&str; 3] = ["major", "minor", "same"];
/// Stelle ohne Bewegung, Teil der Länge vom Ende
pub const NODE: f64 = 0.2242;

#[derive(Clone, Debug, PartialEq)]
pub struct Spiral {
    pub size: f64,
    /// Breite des Bands, Spalt dazwischen, Ø der Scheibe in der Mitte
    pub band: f64,
    pub gap: f64,
    pub middle: f64,
    pub eye: f64,
    /// so weit hängt sie im Bild herunter
    pub drop: f64,
    pub t: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// was geschnitten wird
    pub pieces: Vec<Piece>,
    /// wie es hängt, für die 3D-Ansicht
    pub shown: Vec<Piece>,
    pub size: [f64; 3],
    /// Spirale: Umläufe
    pub turns: f64,
    /// Rohre: oberes Ende und Länge
    pub tubes: Vec<(Place, f64)>,
    /// Schnüre für die 3D-Ansicht: von, bis
    pub cords: Vec<[[f64; 3]; 2]>,
    /// Feld für Text auf dem Segel
    pub text: Option<(usize, [f64; 4])>,
}

pub fn spiral(o: &Spiral) -> Result<Made, String> {
    let g = o.gap.max(o.tool + 0.02);
    let (p, r0, big) = (o.band + g, o.middle / 2.0, o.size / 2.0);
    let turns = (big - r0) / p;
    if turns < 1.5 || r0 < o.eye.max(o.tool) / 2.0 + 4.0 || o.band < 4.0 {
        return Err("small".into());
    }
    // Mitte des Bands; am Anfang liegt es ganz in der Scheibe
    let c = |a: f64| r0 - o.band / 2.0 + p * a / (2.0 * PI);
    let end = 2.0 * PI * turns;
    let n = (end / (PI / 60.0)).ceil() as usize;
    let line: Vec<XY> = (0..=n).map(|i| end * i as f64 / n as f64).map(|a| [c(a) * a.cos(), c(a) * a.sin()]).collect();
    let last = line[n];
    let body = union(area_of(circle([0.0; 2], r0)), &[ribbon(&line, o.band)])?;
    let body = union(body, &[area_of(circle(last, o.band / 2.0))])?;
    let eye = o.eye.max(o.tool) / 2.0;
    let mut holes = vec![area_of(circle([0.0; 2], eye))];
    let low = (0.22 * o.band).max(1.0).max(o.tool / 2.0);
    if o.band / 2.0 - low >= 2.0 {
        holes.push(area_of(circle(last, low)));
    }
    let area = plate(body, &holes)?;
    let mut out = Made { turns, size: [o.size, o.size, o.drop], ..Default::default() };
    out.pieces.push(Piece::new("wspSpiral", area, vec![Place::flat([0.0; 3])]));
    // Bild: das Band in kurzen, leicht geneigten Stücken
    out.shown.push(Piece::new("wspSpiral", plate(area_of(circle([0.0; 2], r0)), &[area_of(circle([0.0; 2], eye))])?, vec![Place::flat([0.0; 3])]));
    let k = (end / (PI / 12.0)).ceil() as usize;
    let da = end / k as f64;
    // unten hängt es weiter auseinander als oben
    let z = |a: f64| -o.drop * (a / end).powf(1.25);
    for i in 0..k {
        let a = (i as f64 + 0.5) * da;
        let r = c(a);
        let ring: Vec<XY> = [(-0.52, -1.0), (-0.52, 1.0), (0.0, 1.0), (0.52, 1.0), (0.52, -1.0), (0.0, -1.0)].iter().map(|(u, s)| { let (w, q) = (u * da, r + p * u * da / (2.0 * PI) + s * o.band / 2.0); [q * w.cos() - r, q * w.sin()] }).collect();
        let slope = (z(a + 0.5 * da) - z(a - 0.5 * da)) / (r * da);
        let l = (1.0 + slope * slope).sqrt();
        let (s, co) = a.sin_cos();
        out.shown.push(Piece::new("wspSpiral", area_of(ring.iter().rev().copied().collect()), vec![Place { o: [r * co, r * s, z(a)], u: [co, s, 0.0], v: [-s / l, co / l, slope / l] }]));
    }
    out.cords.push([[0.0, 0.0, 0.25 * o.size + o.t], [0.0, 0.0, o.t]]);
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chime {
    pub count: usize,
    /// Ø der Rohre und Länge des längsten
    pub d: f64,
    pub long: f64,
    pub scale: String,
    /// Umriss der oberen Scheibe und des Segels: Name aus `contours`, sonst rund bzw. ein Tropfen
    pub top: String,
    pub sail: String,
    /// Höhe des Segels, Ø der Löcher für die Schnur
    pub wind: f64,
    pub cord: f64,
    /// Form (Ø 1) als Ausschnitt im Segel
    pub motif: Vec<XY>,
    pub t: f64,
    pub tool: f64,
}
pub fn ratios(scale: &str) -> [f64; 8] {
    match scale {
        "minor" => [1.0, 6.0 / 5.0, 4.0 / 3.0, 3.0 / 2.0, 9.0 / 5.0, 2.0, 12.0 / 5.0, 8.0 / 3.0],
        "same" => [1.0; 8],
        _ => [1.0, 9.0 / 8.0, 5.0 / 4.0, 3.0 / 2.0, 5.0 / 3.0, 2.0, 9.0 / 4.0, 5.0 / 2.0],
    }
}
/// Längen der Rohre, das längste zuerst
pub fn lengths(o: &Chime) -> Vec<f64> {
    ratios(&o.scale).iter().take(o.count.clamp(3, 8)).map(|r| o.long / r.sqrt()).collect()
}
/// Tropfen, Spitze oben bei (0, h), rund unten
fn drop_shape(h: f64) -> Vec<XY> {
    let r = 0.32 * h;
    // Berührpunkte der Seiten am Kreis um (0, r)
    let a = (r / (h - r)).asin();
    let mut p: Vec<(XY, f64)> = vec![([0.0, h], 0.12 * h)];
    let (from, to) = (PI - a, 2.0 * PI + a);
    p.extend((0..=64).map(|i| from + (to - from) * i as f64 / 64.0).map(|k| ([r * k.cos(), r + r * k.sin()], 0.0)));
    filleted(&p)
}

pub fn chime(o: &Chime) -> Result<Made, String> {
    let n = o.count.clamp(3, 8);
    let hole = o.cord.max(o.tool) / 2.0;
    // Kreis der Rohre: zwischen zwei Rohren bleibt Luft, und innen Platz für den Klöppel
    let air = (0.45 * o.d).max(10.0);
    let rc = ((o.d + 12.0) / 2.0 / (PI / n as f64).sin()).max(o.d / 2.0 + air + 16.0);
    let hit = rc - o.d / 2.0 - air;
    // die Schnur eines Rohrs läuft an zwei Stellen durch die Scheibe, nebeneinander auf dem Kreis
    let side = (0.4 * o.d).max(hole + 1.5);
    let far = (rc * rc + side * side).sqrt() + hole + (1.2 * o.t).max(5.0);
    let ring = crate::contours::around(&o.top, far).filter(|_| crate::contours::ALL.contains(&o.top.as_str())).unwrap_or_else(|| circle([0.0; 2], far));
    let bore = |c: XY| area_of(circle(c, hole));
    let mut holes = vec![bore([0.0; 2])];
    let mut out = Made::default();
    let list = lengths(o);
    let down = 0.12 * o.long + 20.0;
    // lange und kurze Rohre abwechselnd gegenüber: so hängt es gerade
    let order: Vec<usize> = (0..n).map(|i| if i % 2 == 0 { i / 2 } else { n - 1 - i / 2 }).collect();
    for (i, j) in order.iter().enumerate() {
        let a = PI / 2.0 + 2.0 * PI * i as f64 / n as f64;
        let (s, c) = a.sin_cos();
        for k in [-side, side] {
            let q = [rc * c - k * s, rc * s + k * c];
            holes.push(bore(q));
            // die Schnur geht zum Loch im Rohr
            let l = list[*j];
            out.cords.push([[q[0], q[1], 0.0], [rc * c - 0.5 * o.d * k.signum() * s, rc * s + 0.5 * o.d * k.signum() * c, -down - NODE * l]]);
        }
        let l = list[*j];
        out.tubes.push((Place::flat([rc * c, rc * s, -down - l]), l));
    }
    // drei Löcher zum Aufhängen, zwischen Mitte und Rohren
    let rh = 0.5 * hit.max(hole * 2.0 + 8.0);
    for k in 0..3 {
        let (s, c) = (PI / 2.0 + PI / n as f64 + k as f64 * 2.0 * PI / 3.0).sin_cos();
        holes.push(bore([rh * c, rh * s]));
        out.cords.push([[rh * c, rh * s, o.t], [0.0, 0.0, o.t + 1.6 * far]]);
    }
    let top = plate(area_of(ring), &holes)?;
    out.pieces.push(Piece::new("wspTop", top, vec![Place::flat([0.0; 3])]));
    let mid = -down - 0.5 * list[n / 2];
    out.pieces.push(Piece::new("wspStriker", plate(area_of(circle([0.0; 2], hit)), &[bore([0.0; 2])])?, vec![Place::flat([0.0, 0.0, mid])]));
    // --- Segel: hängt unter dem längsten Rohr
    let h = o.wind;
    let shape = crate::contours::contour(&o.sail, h).map(|r| { let b = crate::motifs::bounds(&r); r.into_iter().map(|q| [q[0], q[1] - b[1]]).collect::<Vec<XY>>() }).unwrap_or_else(|| drop_shape(h));
    let up = crate::contours::top(&shape);
    // so weit unter die Kante, dass rundum Holz bleibt
    let mut y = up - hole - 3.0;
    while y > 0.4 * h && gap(&shape, [0.0, y]) < hole + 3.0 {
        y -= 0.25;
    }
    let mut cuts = vec![bore([0.0, y])];
    let free = |q: XY| gap(&shape, q).min((q[0].hypot(q[1] - y)) - hole);
    if o.motif.len() > 2 {
        let c = (0..80).map(|i| [0.0, y * i as f64 / 80.0]).max_by(|a, b| free(*a).total_cmp(&free(*b))).unwrap_or([0.0; 2]);
        let d = 2.0 * (free(c) - (1.5 * o.t).max(6.0));
        if d >= 12.0f64.max(2.0 * o.tool) {
            cuts.push(area_of(if o.tool > 0.0 { crate::flatkit::soften(&put(&o.motif, c, d, 0.0), o.tool / 2.0, 0.0) } else { put(&o.motif, c, d, 0.0) }));
        }
    } else {
        // Schrift unter dem Loch
        let lower: Vec<XY> = shape.iter().map(|q| [q[0], q[1].min(y - hole - 4.0)]).collect();
        out.text = crate::contours::field(&lower, 2.6, (0.6 * o.t).max(4.0)).map(|f| (2, f));
    }
    let low = -down - list[0] - 40.0 - h;
    out.pieces.push(Piece::new("wspSail", plate(area_of(shape), &cuts)?, vec![Place::front([0.0, o.t / 2.0, low])]));
    out.cords.push([[0.0, 0.0, 0.0], [0.0, 0.0, mid + o.t]]);
    out.cords.push([[0.0, 0.0, mid], [0.0, 0.0, low + y]]);
    out.shown = out.pieces.clone();
    out.size = [2.0 * far, 2.0 * far, o.t - low];
    Ok(out)
}
pub fn spiral_preset() -> Spiral {
    Spiral { size: 220.0, band: 9.0, gap: 1.2, middle: 36.0, eye: 3.0, drop: 260.0, t: 3.0, tool: 0.0 }
}
pub fn chime_preset() -> Chime {
    Chime { count: 5, d: 20.0, long: 400.0, scale: "major".into(), top: "round".into(), sail: "drop".into(), wind: 90.0, cord: 3.0, motif: vec![], t: 6.0, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{span, thinnest};
    use crate::kit::{clash, inside};

    #[test]
    fn every_spiral_is_one_piece() {
        for (size, band, g, middle, tool) in [(220.0, 9.0, 1.2, 36.0, 0.0), (120.0, 6.0, 0.8, 24.0, 0.0), (400.0, 20.0, 3.0, 80.0, 6.0), (300.0, 5.0, 1.0, 30.0, 0.0)] {
            let s = spiral(&Spiral { size, band, gap: g, middle, tool, ..spiral_preset() }).unwrap();
            let a = &s.pieces[0].area;
            assert_eq!(a.len(), 1, "{size}");
            assert!(a[0].len() <= 3, "{size}: {} rings", a[0].len());
            let th = thinnest(a).unwrap();
            assert!(th.0 > 1.3, "{size}: {th:?}");
            let b = span(a);
            assert!(b[2] - b[0] <= size + 0.01 && b[2] - b[0] > 0.9 * size, "{size}: {b:?}");
            // Spalt überall gleich: auf einem Strahl liegen Band und Spalt im Wechsel
            let gg = g.max(tool + 0.02);
            let y = |r: f64| inside(a, r * 0.6, r * 0.8);
            let (mut on, mut runs) = (true, vec![]);
            let (mut r, mut from) = (tool.max(3.0) / 2.0 + 0.5, 0.0);
            while r < size / 2.0 - band {
                r += 0.02;
                if y(r) != on {
                    if !on {
                        runs.push(r - from);
                    }
                    (on, from) = (!on, r);
                }
            }
            assert!(runs.len() >= 2 && runs.iter().all(|v| (v - gg).abs() < 0.12), "{size}: {runs:?}");
        }
        assert!(spiral(&Spiral { size: 60.0, ..spiral_preset() }).is_err());
    }
    #[test]
    fn every_chime_hangs_free() {
        for top in ["round", "heart", "star", "flower", "cat"] {
            for (count, d, long, tool) in [(5, 20.0, 400.0, 0.0), (3, 12.0, 250.0, 0.0), (8, 30.0, 700.0, 6.0), (6, 16.0, 300.0, 3.0)] {
                for scale in SCALES {
                    let o = Chime { count, d, long, tool, scale: scale.into(), top: top.into(), sail: if top == "round" { "drop".into() } else { top.into() }, motif: if count == 5 { circle([0.0; 2], 0.5) } else { vec![] }, ..chime_preset() };
                    let name = format!("{top} {count} {scale}");
                    let s = chime(&o).unwrap();
                    assert_eq!(clash(&s.pieces, o.t, 0.03), None, "{name}");
                    for p in &s.pieces {
                        assert_eq!(p.area.len(), 1, "{name} {}", p.name);
                        let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                        assert!(th.0 > 1.4, "{name} {}: {th:?}", p.name);
                    }
                    // der Klöppel erreicht die Rohre, berührt sie in Ruhe aber nicht; Nachbarn haben Luft
                    let r = span(&s.pieces[1].area)[2];
                    for (i, (p, l)) in s.tubes.iter().enumerate() {
                        let a = p.o[0].hypot(p.o[1]) - d / 2.0 - r;
                        assert!((9.9..0.5 * d + 10.1).contains(&a), "{name}: {a}");
                        let q = s.tubes[(i + 1) % count].0;
                        assert!((p.o[0] - q.o[0]).hypot(p.o[1] - q.o[1]) >= d + 11.9, "{name}");
                        let z = s.pieces[1].at[0].o[2];
                        assert!(p.o[2] < z && p.o[2] + l > z + o.t, "{name}: striker beside a tube");
                    }
                    if let Some((i, b)) = s.text {
                        assert!([[0, 1], [2, 1], [2, 3], [0, 3]].iter().all(|k| inside(&s.pieces[i].area, b[k[0]], b[k[1]])), "{name}: {b:?}");
                    } else {
                        assert_eq!(count, 5, "{name}: no place for a text");
                    }
                }
            }
        }
    }
    /// von Hand: eine Oktave höher = Länge / √2; Quinte (3 : 2) von 400 mm: 326,6 mm
    #[test]
    fn lengths_by_hand() {
        let l = lengths(&Chime { count: 8, ..chime_preset() });
        assert!((l[3] - 326.599).abs() < 1e-3 && (l[5] - 282.843).abs() < 1e-3, "{l:?}");
    }
}
