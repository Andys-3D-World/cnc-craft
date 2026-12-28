//! FACHTEILER MIT RAUTEN: Stege laufen schräg unter 45° in beide Richtungen und ergeben rautenförmige Fächer, für Flaschen,
//! Socken oder Rollen. Jeder Steg endet knapp vor den Wänden der Kiste, gesteckt wird mit Schlitzen bis zur halben Höhe.
use crate::slotparts::{inner_size, make_part, msg, round1, DividerOptions};
use serde_json::{json, Value};

type XY = [f64; 2];

/// Steg: Mittellinie ab `from` in Richtung `dir`, `len` lang; Schlitze in mm ab dem Anfang
#[derive(Clone, Debug)]
pub struct Strip {
    pub from: XY,
    pub dir: XY,
    pub len: f64,
    pub slots: Vec<f64>,
}

/// Stück der Geraden durch `p` in Richtung `d`, bei dem der ganze Steg (Dicke `t`) im Rechteck g … w − g, g … h − g bleibt
fn within(p: XY, d: XY, t: f64, w: f64, h: f64, g: f64) -> Option<[f64; 2]> {
    let mut r = [f64::MIN, f64::MAX];
    for s in [-t / 2.0, t / 2.0] {
        let q = [p[0] - d[1] * s, p[1] + d[0] * s];
        for (k, top) in [(0, w - g), (1, h - g)] {
            let (a, b) = ((g - q[k]) / d[k], (top - q[k]) / d[k]);
            r = [r[0].max(a.min(b)), r[1].min(a.max(b))];
        }
    }
    (r[1] - r[0] > t).then_some(r)
}

/// `n` Rauten nebeneinander in der Breite; die beiden Scharen, erst schräg nach rechts oben, dann nach links oben
pub fn strips(w: f64, h: f64, n: f64, t: f64, play: f64, gap: f64) -> [Vec<Strip>; 2] {
    let step = w / n;
    let k = std::f64::consts::FRAC_1_SQRT_2;
    let dirs = [[k, k], [-k, k]];
    // Geraden durch die Mitte des Bodens, eine halbe Raute versetzt: eine Raute liegt genau in der Mitte
    let count = ((w + h) / step).ceil() as i64 + 1;
    let line = |i: i64| [w / 2.0 + (i as f64 + 0.5) * step, h / 2.0];
    let mut raw: [Vec<(XY, [f64; 2])>; 2] = dirs.map(|d| (-count..=count).map(line).filter_map(|p| within(p, d, t, w, h, gap).map(|r| (p, r))).collect());
    // Kreuzung zweier Geraden: auf beiden gleich weit von ihrem Punkt auf der Mittelhöhe
    let cross = |a: XY, b: XY| (b[0] - a[0]) * k;
    // zu nah am Ende bliebe neben dem Schlitz kein Holz: Der kürzere Überstand endet dann vor dem anderen Steg
    let need = (t + play) / 2.0 + t.max(4.0);
    let [first, second] = &mut raw;
    for a in first.iter_mut() {
        for b in second.iter_mut() {
            let s = cross(a.0, b.0);
            let over = |r: &[f64; 2], v: f64| [v - r[0], r[1] - v];
            let (oa, ob) = (over(&a.1, s), over(&b.1, s));
            let low = |o: [f64; 2]| o[0].min(o[1]);
            if low(oa) < -t / 2.0 + 1e-6 || low(ob) < -t / 2.0 + 1e-6 || (low(oa) >= need && low(ob) >= need) {
                continue;
            }
            let (r, o) = if low(oa) <= low(ob) { (&mut a.1, oa) } else { (&mut b.1, ob) };
            let back = t / 2.0 + play.max(0.05);
            if o[0] < o[1] { r[0] = r[0].max(s + back) } else { r[1] = r[1].min(s - back) }
        }
    }
    let made = |mine: usize| -> Vec<Strip> {
        raw[mine].iter().map(|(p, r)| {
            let mut slots: Vec<f64> = raw[1 - mine].iter().filter_map(|(q, z)| {
                let s = if mine == 0 { cross(*p, *q) } else { cross(*q, *p) };
                [r, z].iter().all(|r| s - r[0] >= need - 1e-9 && r[1] - s >= need - 1e-9).then_some(s - r[0])
            }).collect();
            slots.sort_by(f64::total_cmp);
            Strip { from: [p[0] + dirs[mine][0] * r[0], p[1] + dirs[mine][1] * r[0]], dir: dirs[mine], len: r[1] - r[0], slots }
        // ohne Schlitz hielte ihn nichts
        }).filter(|s| !s.slots.is_empty()).collect()
    };
    [made(0), made(1)]
}

/// Ergebnis wie `divider()`: Teile mit `at` (Anfang der Mittellinie) und `dir`, dazu die lichte Weite einer Raute
pub fn diagonal(o: &DividerOptions) -> Result<Value, String> {
    let t = o.thickness;
    let (w, d, ih) = inner_size(o);
    let h = if o.divider_height > 0.0 { o.divider_height } else { ih };
    let stop = |key: &str| Ok(json!({ "parts": [], "errors": [msg(key, &[])], "warnings": [], "partH": h, "slotDepth": h / 2.0 }));
    if !(t > 0.0 && w > 0.0 && d > 0.0 && h > 0.0) {
        return stop("div.errSize");
    }
    let n = o.cols.round().max(1.0);
    let cell = w / n * std::f64::consts::FRAC_1_SQRT_2 - t;
    // mindestens so groß, dass zwischen zwei Schlitzen Holz bleibt
    if cell < 2.0 * t.max(4.0) + o.clearance {
        return stop("div.errTooMany");
    }
    let [right, left] = strips(w, d, n, t, o.clearance, o.gap);
    if right.is_empty() || left.is_empty() {
        return stop("div.errSize");
    }
    let mut parts = vec![];
    for (list, kind, from) in [(right, "diagRight", "top"), (left, "diagLeft", "bottom")] {
        for s in list {
            let mut p = make_part(kind, s.len, h, &s.slots, from, false, o)?;
            (p["at"], p["dir"]) = (json!(s.from), json!(s.dir));
            parts.push(p);
        }
    }
    let mut warnings = vec![];
    let sw = t + o.clearance;
    if h > ih + 1e-6 {
        warnings.push(msg("div.warnTall", &[("a", round1(h)), ("b", round1(ih))]));
    }
    if h < 2.0 * t {
        warnings.push(msg("div.warnLow", &[]));
    }
    if o.tool > sw {
        warnings.push(msg("div.warnTool", &[("a", round1(o.tool)), ("b", round1(sw))]));
    }
    if o.tool > 0.0 && o.relief == "none" {
        warnings.push(msg("div.warnNoRelief", &[]));
    }
    if o.tool <= 0.0 && o.kerf > t / 2.0 {
        warnings.push(msg("div.warnKerf", &[]));
    }
    Ok(json!({ "parts": parts, "partH": h, "slotDepth": h / 2.0, "cell": cell, "errors": [], "warnings": warnings }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ecken eines Stegs im Grundriss
    fn corners(s: &Strip, t: f64) -> [XY; 4] {
        [(0.0, -1.0), (s.len, -1.0), (s.len, 1.0), (0.0, 1.0)].map(|(a, b)| [s.from[0] + s.dir[0] * a - s.dir[1] * b * t / 2.0, s.from[1] + s.dir[1] * a + s.dir[0] * b * t / 2.0])
    }

    /// Alles bleibt in der Kiste; wo sich zwei Stege treffen, haben beide einen Schlitz, sonst berühren sie sich nicht
    #[test]
    fn every_strip_fits_the_box_and_the_others() {
        let mut checked = 0;
        for (w, h) in [(300.0, 300.0), (400.0, 250.0), (250.0, 410.0), (333.0, 217.0), (500.0, 90.0), (600.0, 377.0)] {
            for n in 2..7 {
                for t in [3.0, 6.0, 12.0] {
                    let (play, gap) = (0.2, 0.5);
                    if w / n as f64 * 0.7071 - t < 2.0 * f64::max(t, 4.0) + play {
                        continue;
                    }
                    let [a, b] = strips(w, h, n as f64, t, play, gap);
                    assert!(!a.is_empty() && !b.is_empty(), "{w} {h} {n} {t}");
                    for s in a.iter().chain(&b) {
                        for q in corners(s, t) {
                            assert!(q[0] > gap - 1e-6 && q[0] < w - gap + 1e-6 && q[1] > gap - 1e-6 && q[1] < h - gap + 1e-6, "{w} {h} {n} {t}: {q:?}");
                        }
                        assert!(s.slots.windows(2).all(|v| v[1] - v[0] > t + play + t.max(4.0) - 1e-6), "{w} {h} {n} {t} {:?}", s.slots);
                    }
                    for p in &a {
                        for q in &b {
                            // Lage der Kreuzung auf beiden
                            let e = [q.from[0] - p.from[0], q.from[1] - p.from[1]];
                            let (u, v) = (e[0] * p.dir[0] + e[1] * p.dir[1], -(e[0] * q.dir[0] + e[1] * q.dir[1]));
                            let slot = |s: &Strip, x: f64| s.slots.iter().any(|y| (x - y).abs() < 1e-6);
                            assert_eq!(slot(p, u), slot(q, v), "{w} {h} {n} {t}");
                            if !slot(p, u) {
                                let out = |s: &Strip, x: f64| x < -t / 2.0 + 2e-6 || x > s.len + t / 2.0 - 2e-6;
                                assert!(out(p, u) || out(q, v), "{w} {h} {n} {t}: {u} of {}, {v} of {}", p.len, q.len);
                            }
                            checked += 1;
                        }
                    }
                }
            }
        }
        assert!(checked > 500, "{checked}");
    }

    /// von Hand: 300 × 300, zwei Rauten: Geraden im Abstand 150, die Raute in der Mitte hat 106,07 − 3 lichte Weite
    #[test]
    fn a_square_box_by_hand() {
        let o = DividerOptions { width: 300.0, depth: 300.0, height: 80.0, outside: false, wall: 0.0, thickness: 3.0, cols: 2.0, rows: 1.0, col_sizes: String::new(), row_sizes: String::new(),
            clearance: 0.2, gap: 0.0, kerf: 0.0, tool: 0.0, relief: "none".into(), divider_height: 0.0, outer: "none".into() };
        let r = diagonal(&o).unwrap();
        assert!((r["cell"].as_f64().unwrap() - 103.066).abs() < 0.001, "{}", r["cell"]);
        let parts = r["parts"].as_array().unwrap();
        // je zwei Geraden 75 neben der Mitte: 225 · √2 lang, an beiden Enden 1,5 kürzer, jede mit zwei Kreuzungen
        assert_eq!(parts.len(), 4);
        for p in parts {
            assert!((p["w"].as_f64().unwrap() - (225.0 * 2f64.sqrt() - 3.0)).abs() < 1e-6, "{}", p["w"]);
            assert_eq!(p["slots"].as_array().unwrap().len(), 2);
        }
        assert_eq!(diagonal(&DividerOptions { cols: 40.0, ..o.clone() }).unwrap()["errors"][0]["key"], "div.errTooMany");
        assert_eq!(diagonal(&DividerOptions { width: 0.0, ..o }).unwrap()["errors"][0]["key"], "div.errSize");
    }
}
