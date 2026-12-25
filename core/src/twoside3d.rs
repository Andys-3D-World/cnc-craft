//! 3D-FRÄSEN VON BEIDEN SEITEN: aus einem Modell die Vorder- oder Rückseite für das normale 3D-Fräsen (cam3d.rs) machen.
//!
//! Das Material wird nach der Vorderseite umgedreht (um eine Linie durch die Mitte des Modells); zwei Passstifte auf dieser
//! Linie halten die Lage. X/Y-Nullpunkt bleibt, Z 0 ist auf jeder Seite wieder die Material-Oberkante. Jede Seite fräst bis
//! zur Trennhöhe (ein Stück darüber hinaus); Haltestege verbinden das Teil auf dieser Höhe mit dem Material ringsum.
//! Nur Rechnung – Fenster: src-ui/c3dh.rs.

type P3 = [f64; 3];
type Tri = [P3; 3];

#[derive(Clone, Debug)]
pub struct Two {
    /// false = Vorderseite, true = Rückseite (umgedreht)
    pub back: bool,
    /// true = links/rechts wenden (um eine Linie in Y-Richtung), false = vorn/hinten (um eine Linie in X-Richtung)
    pub lr: bool,
    /// Materialdicke
    pub thick: f64,
    /// Modell-Oberkante so weit unter der Material-Oberkante (Vorderseite)
    pub under: f64,
    /// Trennhöhe unter der Material-Oberkante (Vorderseite)
    pub part: f64,
    /// so weit fräst jede Seite über die Trennhöhe hinaus
    pub overlap: f64,
    /// Haltestege: 0, 2 oder 4
    pub tabs: u32,
    pub tab_w: f64,
    pub tab_h: f64,
    /// so weit neben dem Modell wird freigefräst (Ø des dicksten Fräsers); 0 = gar nicht
    pub reach: f64,
}

/// Auftrag für eine Seite: Dreiecke (Maschine, Z 0 = Material-Oberkante dieser Seite) und Werte für cam3d::Job
#[derive(Clone, Debug)]
pub struct Side {
    pub tris: Vec<Tri>,
    /// x0, y0, Größe X, Größe Y, Höhe von allem (Modell + Stege)
    pub place: [f64; 5],
    /// Material über der Modell-Oberkante
    pub stock_top: f64,
    /// tiefste Stelle unter der Modell-Oberkante (negativ)
    pub floor: f64,
    /// Fläche des Modells ohne Stege
    pub bounds: [f64; 4],
    pub tabs: usize,
}

fn fin(v: f64) -> bool {
    v.is_finite()
}

/// Modell an seinen Platz rücken: x0/y0 unten links, Größe, Oberkante auf −under
fn placed(pos: &[f64], at: [f64; 5], under: f64) -> Vec<Tri> {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in pos.chunks_exact(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = [at[2], at[3], at[4]];
    let f = |k: usize| if hi[k] - lo[k] > 1e-9 { size[k] / (hi[k] - lo[k]) } else { 1.0 };
    let (kx, ky, kz) = (f(0), f(1), f(2));
    pos.chunks_exact(9)
        .map(|t| {
            let v = |i: usize| [(t[i] - lo[0]) * kx + at[0], (t[i + 1] - lo[1]) * ky + at[1], (t[i + 2] - hi[2]) * kz - under];
            [v(0), v(3), v(6)]
        })
        .collect()
}

/// Wo ein Strahl von außen (Achse a, dir = +1 nach rechts/hinten) bei (andere Achse = q, z) zuerst auf das Modell trifft
fn first_hit(tris: &[Tri], a: usize, dir: f64, q: f64, z: f64) -> Option<f64> {
    let b = 1 - a;
    // etwas neben runden Werten, damit der Strahl nicht genau auf Kanten liegt
    let (q, z) = (q + 1.7e-5, z + 2.3e-5);
    let mut best: Option<f64> = None;
    for t in tris {
        let e = |p: &P3, r: &P3| (r[b] - p[b]) * (z - p[2]) - (r[2] - p[2]) * (q - p[b]);
        let (w0, w1, w2) = (e(&t[1], &t[2]), e(&t[2], &t[0]), e(&t[0], &t[1]));
        if !((w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0) || (w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0)) {
            continue;
        }
        let s = w0 + w1 + w2;
        if s.abs() < 1e-15 {
            continue;
        }
        let v = (w0 * t[0][a] + w1 * t[1][a] + w2 * t[2][a]) / s;
        if best.is_none_or(|x| (v - x) * dir < 0.0) {
            best = Some(v);
        }
    }
    best
}

fn bar(lo: P3, hi: P3, out: &mut Vec<Tri>) {
    let c = |i: usize| -> P3 { [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }] };
    for q in [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] {
        out.push([c(q[0]), c(q[1]), c(q[2])]);
    }
}

/// Haltestege: Balken auf Trennhöhe von außen bis ins Modell
fn make_tabs(model: &[Tri], at: [f64; 5], t: &Two) -> Vec<Tri> {
    let mut out = vec![];
    if t.tabs == 0 || t.reach <= 0.0 || !(t.tab_w > 0.0 && t.tab_h > 0.0) {
        return out;
    }
    let (z0, z1) = ((-t.part - t.tab_h / 2.0).max(-t.thick), (-t.part + t.tab_h / 2.0).min(0.0));
    let size = [at[2], at[3]];
    // zwei Stege an den Enden der längeren Seite, vier an allen
    let axes: Vec<usize> = if t.tabs >= 4 {
        vec![0, 1]
    } else if size[0] >= size[1] {
        vec![0]
    } else {
        vec![1]
    };
    for a in axes {
        let b = 1 - a;
        let half = (t.tab_w / 2.0).min(size[b] / 2.0);
        for dir in [1.0, -1.0] {
            // in der Mitte der Seite; wo nichts zu treffen ist, schrittweise daneben
            for k in 0..9 {
                let off = (k as f64 / 2.0).ceil() * if k % 2 == 1 { 1.0 } else { -1.0 } * size[b] * 0.1;
                // so breit wie die Seite: durch das Runden kann die untere Grenze ein Haar über der oberen liegen
                let lo = at[b] + half;
                let q = (at[b] + size[b] / 2.0 + off).clamp(lo, (at[b] + size[b] - half).max(lo));
                let mut hits = vec![];
                for u in [-0.95, -0.5, 0.0, 0.5, 0.95] {
                    for z in [z0 + (z1 - z0) * 0.02, (z0 + z1) / 2.0, z1 - (z1 - z0) * 0.02] {
                        hits.extend(first_hit(model, a, dir, q + u * half, z));
                    }
                }
                if hits.is_empty() {
                    continue;
                }
                // so weit hinein, dass der Steg auf ganzer Breite ansetzt – höchstens bis zur Mitte
                let deep = hits.iter().copied().fold(f64::NEG_INFINITY, |m, v| m.max(v * dir)) + 0.5;
                let mid = (at[a] + size[a] / 2.0) * dir;
                let inner = deep.min(mid) * dir;
                let outer = if dir > 0.0 { at[a] - t.reach - 3.0 } else { at[a] + size[a] + t.reach + 3.0 };
                let (mut lo, mut hi) = ([0.0, 0.0, z0], [0.0, 0.0, z1]);
                lo[a] = inner.min(outer);
                hi[a] = inner.max(outer);
                lo[b] = q - half;
                hi[b] = q + half;
                bar(lo, hi, &mut out);
                break;
            }
        }
    }
    out
}

/// Passen die Werte? Fehler: "thick" = Modell höher als das Material, "under" = ragt heraus, "part" = Trennhöhe liegt
/// nicht im Modell
pub fn check(at: [f64; 5], t: &Two) -> Result<(), &'static str> {
    let h = at[4];
    if !at.iter().all(|v| fin(*v)) || !(at[2] > 0.0 && at[3] > 0.0 && h > 0.0) || !(fin(t.thick) && t.thick > 0.0) {
        return Err("thick");
    }
    if h > t.thick + 1e-6 {
        return Err("thick");
    }
    if !(fin(t.under) && t.under >= -1e-6 && t.under + h <= t.thick + 1e-6) {
        return Err("under");
    }
    if !(fin(t.part) && t.part >= t.under - 1e-6 && t.part <= t.under + h + 1e-6) {
        return Err("part");
    }
    Ok(())
}

/// Eine Seite. pos = Dreiecke des Modells (9 Zahlen je Dreieck), at = x0, y0, Größe X, Größe Y, Höhe. Fehler wie check
pub fn side(pos: &[f64], at: [f64; 5], t: &Two) -> Result<Side, &'static str> {
    check(at, t)?;
    let under = t.under.max(0.0);
    let mut tris = placed(pos, at, under);
    let tabs = make_tabs(&tris, at, t);
    let n = tabs.len() / 12;
    tris.extend(tabs);
    if t.back {
        let (a, c) = if t.lr { (0, at[0] + at[2] / 2.0) } else { (1, at[1] + at[3] / 2.0) };
        for p in tris.iter_mut().flatten() {
            p[a] = 2.0 * c - p[a];
            p[2] = -t.thick - p[2];
        }
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in tris.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let depth = if t.back { t.thick - t.part } else { t.part };
    let floor = (-depth - t.overlap.max(0.0)).max(-t.thick);
    let stock_top = (-hi[2]).max(0.0);
    let rel = floor + stock_top;
    if rel > -0.01 {
        return Err("part");
    }
    Ok(Side {
        tris,
        place: [lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]],
        stock_top,
        floor: rel,
        bounds: [at[0], at[1], at[0] + at[2], at[1] + at[3]],
        tabs: n,
    })
}

/// Mitten der zwei Passstifte: auf der Wende-Linie, außerhalb dessen, was gefräst wird
pub fn pins(at: [f64; 5], lr: bool, reach: f64, dia: f64) -> [[f64; 2]; 2] {
    let (cx, cy) = (at[0] + at[2] / 2.0, at[1] + at[3] / 2.0);
    let off = reach.max(0.0) + dia / 2.0 + 5.0;
    if lr {
        [[cx, at[1] - off], [cx, at[1] + at[3] + off]]
    } else {
        [[at[0] - off, cy], [at[0] + at[2] + off, cy]]
    }
}

/// Loch für einen Passstift als Spirale (Fräser schmaler als das Loch): Punkte von knapp über dem Material bis auf `bottom`.
/// None = der Fräser passt nicht (zu dick oder gar nicht schmaler)
pub fn pin_hole(c: [f64; 2], dia: f64, tool: f64, step: f64, bottom: f64) -> Option<Vec<P3>> {
    let r = (dia - tool) / 2.0;
    if !(fin(dia) && fin(tool) && tool > 0.0 && bottom < 0.0 && r >= 0.2 && r <= tool / 2.0) {
        return None;
    }
    // flach genug eintauchen: höchstens 3 Grad und die halbe Zustellung je Runde
    let pitch = (std::f64::consts::TAU * r * 3f64.to_radians().tan()).min(if step > 0.0 { step / 2.0 } else { 0.5 }).clamp(0.05, 1.0);
    const SEG: usize = 24;
    let start = 0.9;
    let n = (((start - bottom) / pitch).ceil() as usize).min(5000) * SEG;
    let on = |i: usize, z: f64| {
        let w = (i % SEG) as f64 / SEG as f64 * std::f64::consts::TAU;
        [c[0] + r * w.cos(), c[1] + r * w.sin(), z]
    };
    let mut out: Vec<P3> = (0..=n).map(|i| on(i, start + (bottom - start) * i as f64 / n as f64)).collect();
    // unten eine volle Runde, dann zur Mitte (weg von der Wand)
    out.extend((1..=SEG).map(|i| on(i, bottom)));
    out.push([c[0], c[1], bottom]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Vec<f64> {
        let mut t = vec![];
        bar([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], &mut t);
        t.iter().flatten().flatten().copied().collect()
    }
    fn two() -> Two {
        Two { back: false, lr: true, thick: 20.0, under: 2.0, part: 8.0, overlap: 0.5, tabs: 2, tab_w: 8.0, tab_h: 3.0, reach: 6.0 }
    }
    const AT: [f64; 5] = [50.0, 30.0, 60.0, 40.0, 12.0];

    #[test]
    fn front_and_back_meet() {
        let f = side(&cube(), AT, &two()).unwrap();
        assert_eq!(f.tabs, 2);
        assert_eq!(f.bounds, [50.0, 30.0, 110.0, 70.0]);
        // Modell 2 mm unter der Oberkante, gefräst wird bis 8 + 0,5 mm
        assert!((f.stock_top - 2.0).abs() < 1e-9 && (f.floor + 6.5).abs() < 1e-9, "{f:?}");
        // Stege an den langen Enden: 6 + 3 mm neben dem Modell
        assert!((f.place[0] - 41.0).abs() < 1e-9 && (f.place[2] - 78.0).abs() < 1e-9, "{:?}", f.place);
        assert!((f.place[1] - 30.0).abs() < 1e-9 && (f.place[3] - 40.0).abs() < 1e-9);
        assert!((f.place[4] - 12.0).abs() < 1e-9);

        let b = side(&cube(), AT, &Two { back: true, ..two() }).unwrap();
        // Unterseite des Modells liegt 20 − 2 − 12 = 6 mm unter der neuen Oberkante, gefräst bis 20 − 8 + 0,5
        assert!((b.stock_top - 6.0).abs() < 1e-9 && (b.floor + 6.5).abs() < 1e-9, "{b:?}");
        assert_eq!(b.bounds, f.bounds);
        // Stege auf derselben Höhe im Material: vorn 6,5…9,5 → hinten 10,5…13,5
        let z: Vec<f64> = b.tris[12..].iter().flatten().map(|p| p[2]).collect();
        let (lo, hi) = (z.iter().copied().fold(f64::INFINITY, f64::min), z.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        assert!((lo + 13.5).abs() < 1e-9 && (hi + 10.5).abs() < 1e-9, "{lo} {hi}");
    }

    #[test]
    fn turning_keeps_the_place_in_the_stock() {
        // Pyramide mit der Spitze außermittig: Stelle im Material muss dieselbe bleiben
        let pos = vec![0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 1.0, 1.0, 2.0];
        let at = [10.0, 20.0, 40.0, 10.0, 10.0];
        let t = Two { tabs: 0, under: 5.0, part: 10.0, ..two() };
        let f = side(&pos, at, &t).unwrap();
        for lr in [true, false] {
            let b = side(&pos, at, &Two { back: true, lr, ..t.clone() }).unwrap();
            for (p, q) in f.tris.iter().flatten().zip(b.tris.iter().flatten()) {
                let turned = if lr { [2.0 * 30.0 - p[0], p[1], -20.0 - p[2]] } else { [p[0], 2.0 * 25.0 - p[1], -20.0 - p[2]] };
                assert!((0..3).all(|k| (turned[k] - q[k]).abs() < 1e-9));
            }
        }
    }

    #[test]
    fn tabs_reach_the_model() {
        // Säule in der Mitte (Ø 10 von 60 × 40): die Stege müssen bis zu ihr hin
        let mut t = vec![];
        bar([0.0, 0.0, 0.0], [60.0, 40.0, 2.0], &mut t);
        bar([25.0, 15.0, 2.0], [35.0, 25.0, 12.0], &mut t);
        let pos: Vec<f64> = t.iter().flatten().flatten().copied().collect();
        let f = side(&pos, AT, &Two { tabs: 4, part: 6.0, ..two() }).unwrap();
        assert_eq!(f.tabs, 4);
        let first: Vec<P3> = f.tris[24..36].iter().flatten().copied().collect();
        let xmax = first.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        assert!((xmax - (50.0 + 25.0 + 0.5)).abs() < 1e-3, "{xmax}");
        // ohne Freifräsen keine Stege
        assert_eq!(side(&pos, AT, &Two { reach: 0.0, ..two() }).unwrap().tabs, 0);
    }

    #[test]
    fn wrong_values_are_named() {
        let e = |t: Two| side(&cube(), AT, &t).unwrap_err();
        assert_eq!(e(Two { thick: 10.0, ..two() }), "thick");
        assert_eq!(e(Two { under: 9.0, ..two() }), "under");
        assert_eq!(e(Two { under: -1.0, ..two() }), "under");
        assert_eq!(e(Two { part: 1.0, ..two() }), "part");
        assert_eq!(e(Two { part: 15.0, ..two() }), "part");
        assert_eq!(e(Two { part: f64::NAN, ..two() }), "part");
        // Trennhöhe genau an der Unterkante: die Rückseite plant nur noch ab
        let b = side(&cube(), AT, &Two { part: 14.0, back: true, ..two() }).unwrap();
        assert!((b.floor + 0.5).abs() < 1e-9 || b.floor < -0.5, "{b:?}");
        // Material genau so dick wie das Modell
        assert!(side(&cube(), AT, &Two { thick: 12.0, under: 0.0, part: 6.0, ..two() }).is_ok());
    }

    #[test]
    fn pins_lie_on_the_turning_line() {
        let p = pins(AT, true, 6.0, 8.0);
        assert_eq!(p, [[80.0, 15.0], [80.0, 85.0]]);
        let p = pins(AT, false, 6.0, 8.0);
        assert_eq!(p, [[35.0, 50.0], [125.0, 50.0]]);
    }

    #[test]
    fn pin_hole_is_a_flat_spiral() {
        let h = pin_hole([10.0, 20.0], 8.0, 6.0, 2.0, -30.0).unwrap();
        assert!((h[0][2] - 0.9).abs() < 1e-9);
        for w in h.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let dz = w[0][2] - w[1][2];
            assert!(dz >= -1e-9 && dz <= l * 0.06 + 1e-9, "{w:?}");
        }
        for p in &h[..h.len() - 1] {
            assert!(((p[0] - 10.0).hypot(p[1] - 20.0) - 1.0).abs() < 1e-9);
        }
        let last = h[h.len() - 1];
        assert!((last[2] + 30.0).abs() < 1e-9 && (last[0] - 10.0).abs() < 1e-9);
        // Fräser so dick wie das Loch oder viel zu klein (Kern bliebe stehen)
        assert!(pin_hole([0.0, 0.0], 6.0, 6.0, 2.0, -30.0).is_none());
        assert!(pin_hole([0.0, 0.0], 12.0, 3.0, 2.0, -30.0).is_none());
    }

    /// Tabs exactly as wide as the part: rounding may turn the limits round, that must not end the program
    #[test]
    fn tabs_as_wide_as_the_part() {
        for i in 1..400 {
            let w = i as f64 * 0.1 + 0.2;
            for x in [0.1, 0.7, 33.3] {
                let r = side(&cube(), [x, x * 1.7, w, w, 12.0], &Two { tab_w: w, ..two() });
                assert!(r.is_ok(), "{w} {x}: {r:?}");
            }
        }
    }
}
