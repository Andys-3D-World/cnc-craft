//! SCHWIBBOGEN: ein Bogen mit einer Landschaft darin und flachen Kerzen obendrauf, bis zu drei Bögen hintereinander auf einer
//! Bodenplatte; dazwischen ist Platz für eine Lichterkette. Welt: x nach rechts, y nach hinten, z nach oben, Mitte x = 0, y = 0.
use crate::flatkit::{area_of, circle, common, cut, filleted, rect, round_rect, sturdy, union, XY};
use crate::kit::{mortises, plate, tabs, tenons, with_tenons, Piece, Place, V3};
use crate::landscape::SceneOptions;
use crate::motifs::{bounds, gap, put};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const SHAPES: [&str; 4] = ["round", "gothic", "house", "flat"];
/// Landschaften aus landscape.rs und layerscene.rs
pub const SCENES: [&str; 18] = [
    "village", "trees", "gifts", "snowmen", "sleigh", "lanterns", "candles", "fence", "easter", "bunnies", "spring", "summer", "beach", "autumn", "harvest", "halloween", "spooky", "none",
];
/// was oben im hintersten Bogen hängt
pub const HANGS: [&str; 7] = ["none", "star", "moon", "bell", "heart", "snowflake", "sun"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub shape: String,
    pub scene: String,
    pub seed: f64,
    pub hang: String,
    /// Breite und Höhe des Bogens ohne Kerzen und Bodenplatte, Breite des Rahmens, Höhe der Leiste unten
    pub w: f64,
    pub h: f64,
    pub rim: f64,
    pub foot: f64,
    /// Bögen hintereinander und der Platz dazwischen
    pub layers: usize,
    pub gap: f64,
    /// Zahl der Kerzen, Höhe ohne Flamme, Loch in der Flamme für ein Lämpchen (0 = keins)
    pub candles: usize,
    pub candle: f64,
    pub led: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Arch {
    pub pieces: Vec<Piece>,
    /// Feld für den Text auf dem vorderen Bogen (Teil 0)
    pub text: [f64; 4],
    pub size: V3,
    /// so viele Kerzen haben Platz
    pub candles: usize,
}

/// Umriss ohne Kerzen: unten eine gerade Leiste bis `foot`, darüber die Form
fn outline(o: &Opts) -> Vec<XY> {
    let (r, s, up) = (o.w / 2.0, o.foot, o.h - o.foot);
    let mut p = vec![[-r, 0.0], [r, 0.0]];
    match o.shape.as_str() {
        "gothic" => {
            // zwei Kreisbögen: Mitte um k hinter der Mittellinie, Spitze beim 1,25-Fachen der halben Breite; dann in die Höhe gezogen
            let hh: f64 = 1.25;
            let k = (hh * hh - 1.0) / 2.0;
            let end = (hh / (1.0 + k)).asin();
            let half: Vec<XY> = (0..=60).map(|i| end * i as f64 / 60.0).map(|a| [r * ((1.0 + k) * a.cos() - k), s + up / hh * (1.0 + k) * a.sin()]).collect();
            p.extend(half.iter().copied());
            p.extend(half.iter().rev().skip(1).map(|q| [-q[0], q[1]]));
        }
        "house" => {
            let eave = s + 0.42 * up;
            p.extend([[r, eave], [0.0, o.h], [-r, eave]]);
        }
        "flat" => {
            let e = (0.28 * o.w).min(0.8 * up);
            let arc: Vec<XY> = (0..=40).map(|i| PI / 2.0 * i as f64 / 40.0).map(|a| [r - e + e * a.cos(), o.h - e + e * a.sin()]).collect();
            p.extend(arc.iter().copied());
            p.extend(arc.iter().rev().map(|q| [-q[0], q[1]]));
        }
        _ => p.extend((0..=120).map(|i| PI * i as f64 / 120.0).map(|a| [r * a.cos(), s + up * a.sin()])),
    }
    p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    p
}
/// Stellen für `n` Kerzen auf der oberen Kante: gleich weit auseinander, außen bleibt etwas frei
fn spots(p: &[XY], foot: f64, n: usize) -> Vec<XY> {
    // die Linie rechts unten bis links unten, ohne die Leiste
    let l: Vec<XY> = p[1..].iter().copied().chain([p[0]]).filter(|q| q[1] >= foot - 1e-6).collect();
    let len: Vec<f64> = l.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect();
    let all: f64 = len.iter().sum();
    let at = |mut s: f64| {
        for (w, d) in l.windows(2).zip(&len) {
            if s <= *d {
                let k = s / d.max(1e-9);
                return [w[0][0] + (w[1][0] - w[0][0]) * k, w[0][1] + (w[1][1] - w[0][1]) * k];
            }
            s -= d;
        }
        l[l.len() - 1]
    };
    (0..n).map(|i| if n == 1 { 0.5 } else { 0.1 + 0.8 * i as f64 / (n - 1) as f64 }).map(|s| at(s * all)).collect()
}
/// Kerze mit Teller und Flamme, ihr Fuß bei `at`; `led` = Loch in der Flamme
fn candle(at: XY, h: f64, led: f64) -> (Vec<Multi>, Option<Multi>) {
    let w = (0.26 * h).max(5.0);
    let (x, y) = (at[0], at[1]);
    let dish = (0.12 * h).max(3.0);
    // Flamme: ein Tropfen, halb so breit wie `f` · 2; er steht so tief in der Kerze, dass er hält
    let f = (0.62 * w).max(led / 2.0 + 2.6);
    let (hh, y1) = (1.55 * f, y + h - 1.2);
    let flame: Vec<XY> = (0..64).map(|i| 2.0 * PI * i as f64 / 64.0).map(|a| [x + f * a.sin() * (a / 2.0).sin().powf(1.5) / 0.702, y1 + hh * (1.0 + a.cos())]).collect();
    let c = [x, y1 + 0.56 * hh];
    let parts = vec![rect(x - w / 2.0, y - 2.0, x + w / 2.0, y + h), area_of(round_rect(x - 1.15 * w, y, x + 1.15 * w, y + dish, dish / 2.0)), area_of(flame)];
    (parts, (led > 0.0).then(|| area_of(circle(c, led / 2.0))))
}

pub fn arch(o: &Opts) -> Result<Arch, String> {
    let (t, w, n) = (o.t, o.w, o.layers.clamp(1, 3));
    let up = o.h - o.foot;
    if o.foot < 3.0 * t.max(4.0) || up < 4.0 * o.rim || w < 8.0 * o.rim || o.rim < 4.0 || (n > 1 && o.gap < 6.0) {
        return Err("small".into());
    }
    let web = (0.5 * t).clamp(1.8, 4.0);
    let slit = o.tool.max(1.2);
    let ring = outline(o);
    let body = area_of(ring.clone());
    let inner = crate::joints::offset_area(&body, -o.rim)?;
    let window = common(inner, rect(-w, o.foot, w, 2.0 * o.h))?;
    let frame = cut(body, &[window.clone()])?;
    let hole = window.iter().flatten().next().cloned().unwrap_or_default();
    let b = bounds(&hole);
    let wh = b[3] - b[1];
    // --- Zapfen in die Bodenplatte
    let at = tabs(w - 2.0 * t, 90.0, t);
    let base = with_tenons(rect(-w / 2.0, 0.0, w / 2.0, 0.6 * o.foot), &tenons([-w / 2.0 + t, 0.0], [w / 2.0 - t, 0.0], &at, t), o.tool)?;
    let mut out = Arch::default();
    // --- Kerzen: nur so viele, wie nebeneinander passen
    let wide = 2.3 * (0.26 * o.candle).max(5.0);
    let mut k = o.candles;
    let mut places = vec![];
    while k > 0 {
        places = spots(&ring, o.foot, k);
        let near = places.windows(2).map(|p| (p[0][0] - p[1][0]).hypot(p[0][1] - p[1][1])).fold(f64::MAX, f64::min);
        if near >= wide + 3.0 {
            break;
        }
        k -= 1;
    }
    out.candles = k;
    let depth = n as f64 * t + (n - 1) as f64 * o.gap;
    let y0 = -depth / 2.0;
    for i in 0..n {
        // je weiter hinten, desto höher und kleiner die Landschaft
        let s = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
        let (ground, item) = (o.foot + wh * (0.07 + 0.2 * s), wh * (0.42 - 0.14 * s));
        // so weit nach außen ist über einem Baum noch Luft
        let mut x = b[2];
        while x > 1.0 && gap(&hole, [x, ground + 0.9 * item]) < 0.0 {
            x -= 1.0;
        }
        let land = SceneOptions {
            x0: b[0] - 2.0,
            x1: b[2] + 2.0,
            bottom: o.foot - 1.0,
            base: ground,
            hill: wh * (0.03 + 0.03 * s),
            item,
            kind: o.scene.clone(),
            seed: o.seed.max(1.0) + 97.0 * i as f64,
            houses: Some(if i == 0 { 0.3 } else { 0.45 }),
        };
        let land = crate::layerscene::layer_scene_in(&land, Some([-x, x]))?.0;
        // dünne Stiele (Tulpen, Blumen) so weit verbreitern, dass sie halten
        let stem = if ["easter", "spring", "summer", "bunnies"].contains(&o.scene.as_str()) { 0.029 * item } else { web };
        let land = crate::flatkit::shifted(&land, ((web - stem) / 2.0 + 0.12).clamp(0.0, web))?;
        let land = if land.is_empty() { land } else { common(land, window.clone())? };
        let mut parts = vec![land];
        let mut holes = vec![];
        if i + 1 == n && o.hang != "none" {
            // Motiv an einem Steg in der Mitte
            let size = 0.24 * wh.min(0.7 * w);
            if let Some(q) = crate::boxpattern::tile(&o.hang) {
                let c = [0.0, b[3] - 0.95 * size];
                parts.push(area_of(put(&q, c, size, 0.0)));
                parts.push(rect(-web * 0.6, c[1] + 0.3 * size, web * 0.6, b[3] + 0.5 * o.rim));
            }
        }
        if i == 0 {
            for q in &places {
                // der Fuß der Kerze sitzt im Rahmen, auch wo er schräg läuft
                let mut y = q[1];
                while gap(&ring, [q[0], y]) < 0.3 * o.rim && y > q[1] - o.rim {
                    y -= 0.5;
                }
                let (c, l) = candle([q[0], y], o.candle, o.led);
                parts.extend(c);
                parts.push(rect(q[0] - 2.0, y - 0.2 * o.rim, q[0] + 2.0, y + 2.0));
                holes.extend(l);
            }
        }
        let mut a = sturdy(&crate::nameconnect::union_many(&[vec![frame.clone()], parts].concat()), web, slit, 6.0)?;
        // unten wieder die geraden Ecken und die Zapfen
        a = union(a, &[base.clone()])?;
        if i > 0 && i + 1 == n {
            // Kabel: Ausschnitt unten zwischen zwei Zapfen
            let c = if at.len() > 1 { (at[at.len() / 2 - 1][1] + at[at.len() / 2][0]) / 2.0 - w / 2.0 + t } else { at[0][1] - w / 2.0 + t + 0.25 * w };
            let r = 4.5_f64.max(o.tool / 2.0);
            holes.push(area_of(filleted(&[([c - r, -5.0], 0.0), ([c + r, -5.0], 0.0), ([c + r, 0.4 * o.foot], r - 0.01), ([c - r, 0.4 * o.foot], r - 0.01)])));
        }
        let a = plate(a, &holes)?;
        if a.len() != 1 {
            return Err("small".into());
        }
        let y = y0 + (i + 1) as f64 * t + i as f64 * o.gap;
        out.pieces.push(Piece::new(["cdaFront", "cdaMid", "cdaBack"][if i == 0 { 0 } else if i + 1 == n { 2 } else { 1 }], a, vec![Place::front([0.0, y, t])]));
    }
    // --- kurze Wände zwischen den Bögen: Sie halten den Abstand und decken die Lichterkette zu
    let mut slots: Vec<Multi> = vec![];
    for i in 0..n {
        slots.extend(mortises([-w / 2.0 + t, y0 + t / 2.0 + i as f64 * (t + o.gap)], false, &at, t, o.play, o.tool));
    }
    if n > 1 {
        let st = tabs(o.gap, 90.0, t);
        let wall = with_tenons(rect(0.0, 0.0, o.gap, o.foot), &tenons([0.0, 0.0], [o.gap, 0.0], &st, t), o.tool)?;
        let mut places = vec![];
        for i in 1..n {
            let y = y0 + i as f64 * t + (i - 1) as f64 * o.gap;
            // außen neben dem letzten Zapfen
            for x in [-w / 2.0 + 0.4 * t, w / 2.0 - 1.4 * t] {
                places.push(Place::side([x, y, t]));
                slots.extend(mortises([x + t / 2.0, y], true, &st, t, o.play, o.tool));
            }
        }
        out.pieces.push(Piece::new("cdaWall", wall, places));
    }
    // --- Bodenplatte: breit genug, dass der Bogen nicht kippt
    let tall = o.h + if k > 0 { 1.4 * o.candle } else { 0.0 };
    let edge = (2.0 * t).max(10.0);
    let (fw, fd) = (w + 2.0 * edge, (depth + 2.0 * edge).max(0.3 * tall));
    let floor = plate(area_of(round_rect(-fw / 2.0, -fd / 2.0, fw / 2.0, fd / 2.0, (0.2 * fd).min(20.0))), &slots)?;
    out.pieces.push(Piece::new("cdaFloor", floor, vec![Place::flat([0.0; 3])]));
    if out.pieces.iter().any(|p| p.area.len() != 1) {
        return Err("small".into());
    }
    let m = (0.16 * o.foot).max(2.5);
    out.text = [-w / 2.0 + 2.0 * m + t, m, w / 2.0 - 2.0 * m - t, o.foot - m];
    let top = crate::flatkit::span(&out.pieces[0].area)[3];
    out.size = [fw, fd, t + top];
    Ok(out)
}

pub fn preset() -> Opts {
    Opts { shape: "round".into(), scene: "village".into(), seed: 4.0, hang: "star".into(), w: 320.0, h: 170.0, rim: 11.0, foot: 24.0, layers: 2, gap: 30.0, candles: 7, candle: 24.0, led: 0.0, t: 4.0, play: 0.1, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{sheet, thinnest};
    use crate::kit::clash;

    #[test]
    fn every_arch_holds_and_goes_together() {
        for (i, scene) in SCENES.into_iter().enumerate() {
            let (t, tool) = [(4.0, 0.0), (3.0, 0.0), (6.0, 3.0), (5.0, 2.0)][i % 4];
            let o = Opts { scene: scene.into(), shape: SHAPES[i % 4].into(), hang: HANGS[i % 7].into(), layers: 1 + i % 3, t, tool, led: if i % 2 == 0 { 5.0 } else { 0.0 }, seed: 1.0 + i as f64, ..preset() };
            let a = arch(&o).unwrap_or_else(|e| panic!("{scene}: {e}"));
            assert_eq!(clash(&a.pieces, t, 0.03), None, "{scene}");
            for p in &a.pieces {
                assert_eq!(p.area.len(), 1, "{scene} {}", p.name);
                let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                assert!(th.0 > 1.6, "{scene} {}: {th:?}", p.name);
            }
            assert_eq!(a.candles, 7, "{scene}");
            assert_eq!(a.pieces.len(), 1 + i % 3 + if i % 3 > 0 { 2 } else { 1 }, "{scene}");
        }
    }
    /// von Hand: zwei Bögen, 4 dick, 30 Luft: 38 tief, dazu je 10 Rand; hoch: 4 Boden + Bogen + Kerze + Flamme
    #[test]
    fn sizes_by_hand() {
        let a = arch(&Opts { hang: "none".into(), ..preset() }).unwrap();
        assert_eq!([a.size[0], a.size[1]], [340.0, (170.0 + 1.4 * 24.0) * 0.3]);
        assert!(a.size[2] > 4.0 + 170.0 + 24.0 && a.size[2] < 4.0 + 170.0 + 45.0, "{:?}", a.size);
        // zu viele Kerzen: nur so viele, wie Platz haben
        let many = arch(&Opts { candles: 40, ..preset() }).unwrap();
        assert!(many.candles > 12 && many.candles < 40, "{}", many.candles);
        // ohne Kerzen endet der Bogen bei seiner Höhe
        let none = arch(&Opts { candles: 0, ..preset() }).unwrap();
        assert!((none.size[2] - 174.0).abs() < 0.05);
        assert!(arch(&Opts { foot: 8.0, ..preset() }).is_err() && arch(&Opts { h: 50.0, ..preset() }).is_err());
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut l: Vec<_> = arch(&preset()).unwrap().pieces;
        for (i, s) in SCENES.into_iter().enumerate() {
            l.extend(arch(&Opts { scene: s.into(), shape: SHAPES[i % 4].into(), hang: HANGS[(i + 1) % 7].into(), layers: 1, led: if i % 2 == 0 { 5.0 } else { 0.0 }, w: 240.0, h: 150.0, candles: 5, ..preset() }).unwrap().pieces.into_iter().take(1));
        }
        sheet("look.svg", &l.into_iter().map(|p| (p.area, p.marks)).collect::<Vec<_>>());
    }
}
