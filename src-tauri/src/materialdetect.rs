//! MATERIAL ERKENNEN – Zwilling von `src/camera/materialDetect.ts`: aus dem entzerrten Kamerabild die Platte, ihre
//! Löcher und ihre 4 Ecken in mm finden (Unterschied zum leeren Bett oder Helligkeit, Otsu-Schwelle, Aufräumen,
//! größte Fläche, kleinstes umschließendes Rechteck).
//!
//! Folgt dem TypeScript Zeile für Zeile, auch beim Rechnen mit Float32Array (Werte werden beim Speichern auf f32
//! gerundet, gerechnet wird in f64). Nur Vergleich: was das Fenster zeigt und übernimmt, rechnet weiter das TypeScript
//! (materialDialog.ts). Bilder kommen als rohe RGBA-Bytes. Fälle: `tests/fixtures/materialdetect-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::js_round;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Job {
    w: usize,
    h: usize,
    #[serde(rename = "hasRef")]
    has_ref: bool,
    #[serde(rename = "mmPerPx")]
    mm_per_px: f64,
    #[serde(default)]
    sensitivity: f64,
    #[serde(rename = "minHoleMm2", default = "thirty")]
    min_hole_mm2: f64,
}
fn thirty() -> f64 {
    30.0
}

/// Helligkeit 0…255
fn lum(d: &[u8], i: usize) -> f64 {
    0.299 * d[i] as f64 + 0.587 * d[i + 1] as f64 + 0.114 * d[i + 2] as f64
}

/// Kasten-Weichzeichner (Radius r) auf einem f32-Feld wie Float32Array
fn blur(a: &[f32], w: usize, h: usize, r: i64) -> Vec<f32> {
    if r <= 0 {
        return a.to_vec();
    }
    let (wi, hi) = (w as i64, h as i64);
    let mut tmp = vec![0f32; a.len()];
    let mut out = vec![0f32; a.len()];
    for y in 0..hi {
        let (mut s, mut n) = (0f64, 0f64);
        for x in -r..wi + r {
            if x + r < wi {
                s += a[(y * wi + x + r) as usize] as f64;
                n += 1.0;
            }
            if x - r - 1 >= 0 {
                s -= a[(y * wi + x - r - 1) as usize] as f64;
                n -= 1.0;
            }
            if x >= 0 && x < wi {
                tmp[(y * wi + x) as usize] = (s / n) as f32;
            }
        }
    }
    for x in 0..wi {
        let (mut s, mut n) = (0f64, 0f64);
        for y in -r..hi + r {
            if y + r < hi {
                s += tmp[((y + r) * wi + x) as usize] as f64;
                n += 1.0;
            }
            if y - r - 1 >= 0 {
                s -= tmp[((y - r - 1) * wi + x) as usize] as f64;
                n -= 1.0;
            }
            if y >= 0 && y < hi {
                out[(y * wi + x) as usize] = (s / n) as f32;
            }
        }
    }
    out
}

/// Otsu-Schwelle für Werte 0…max (256 Stufen)
pub fn otsu(v: &[f32], max: f64, valid: Option<&[u8]>) -> f64 {
    let mut hist = [0f64; 256];
    let mut total = 0f64;
    for i in 0..v.len() {
        if let Some(va) = valid {
            if va[i] == 0 {
                continue;
            }
        }
        let k = mx(0.0, mn(255.0, js_round((v[i] as f64 / max) * 255.0)));
        // NaN wäre im TypeScript ein Eintrag „NaN“ neben dem Feld: zählt nicht mit, total aber schon
        if k.is_finite() {
            hist[k as usize] += 1.0;
        }
        total += 1.0;
    }
    let mut sum = 0f64;
    for (i, &c) in hist.iter().enumerate() {
        sum += i as f64 * c;
    }
    let (mut sum_b, mut w_b, mut best, mut thr) = (0f64, 0f64, 0f64, 128f64);
    for (i, &c) in hist.iter().enumerate() {
        w_b += c;
        if w_b == 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0.0 {
            break;
        }
        sum_b += i as f64 * c;
        let (m_b, m_f) = (sum_b / w_b, (sum - sum_b) / w_f);
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            thr = i as f64;
        }
    }
    ((thr + 0.5) / 255.0) * max
}

/// Maske dehnen (grow) bzw. schrumpfen – quadratisch, Radius r
fn morph(m: &[u8], w: usize, h: usize, r: i64, grow: bool) -> Vec<u8> {
    let f: Vec<f32> = m.iter().map(|&v| v as f32).collect();
    let b = blur(&f, w, h, r);
    b.iter().map(|&v| if grow { (v as f64 > 1e-6) as u8 } else { (v as f64 > 1.0 - 1e-6) as u8 }).collect()
}

/// Zusammenhängende Flächen (4er-Nachbarschaft) mit Wert v: Kennzahl je Pixel, Größen, berührt den Rand
fn components(m: &[u8], w: usize, h: usize, v: u8) -> (Vec<i32>, Vec<usize>, Vec<bool>) {
    let mut label = vec![-1i32; m.len()];
    let (mut sizes, mut edges) = (Vec::new(), Vec::new());
    let mut stack: Vec<usize> = Vec::new();
    for s in 0..m.len() {
        if m[s] != v || label[s] >= 0 {
            continue;
        }
        let id = sizes.len() as i32;
        let (mut size, mut edge) = (0usize, false);
        stack.push(s);
        label[s] = id;
        while let Some(i) = stack.pop() {
            size += 1;
            let (x, y) = (i % w, i / w);
            if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                edge = true;
            }
            if x > 0 && m[i - 1] == v && label[i - 1] < 0 {
                label[i - 1] = id;
                stack.push(i - 1);
            }
            if x < w - 1 && m[i + 1] == v && label[i + 1] < 0 {
                label[i + 1] = id;
                stack.push(i + 1);
            }
            if y > 0 && m[i - w] == v && label[i - w] < 0 {
                label[i - w] = id;
                stack.push(i - w);
            }
            if y < h - 1 && m[i + w] == v && label[i + w] < 0 {
                label[i + w] = id;
                stack.push(i + w);
            }
        }
        sizes.push(size);
        edges.push(edge);
    }
    (label, sizes, edges)
}

#[derive(Clone, Copy)]
struct P {
    x: f64,
    y: f64,
}

/// Kleinstes umschließendes Rechteck (beliebig gedreht) der Punkte → 4 Ecken
fn min_area_rect(pts: &[P]) -> Vec<P> {
    let mut p = pts.to_vec();
    // (a, b) => a.x - b.x || a.y - b.y
    p.sort_by(|a, b| {
        let c = a.x - b.x;
        let v = if c != 0.0 && !c.is_nan() { c } else { a.y - b.y };
        v.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    if p.len() < 3 {
        return p;
    }
    let cross = |o: P, a: P, b: P| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let (mut lo, mut up): (Vec<P>, Vec<P>) = (Vec::new(), Vec::new());
    for &q in &p {
        while lo.len() >= 2 && cross(lo[lo.len() - 2], lo[lo.len() - 1], q) <= 0.0 {
            lo.pop();
        }
        lo.push(q);
    }
    for &q in p.iter().rev() {
        while up.len() >= 2 && cross(up[up.len() - 2], up[up.len() - 1], q) <= 0.0 {
            up.pop();
        }
        up.push(q);
    }
    let mut hull: Vec<P> = lo[..lo.len() - 1].to_vec();
    hull.extend_from_slice(&up[..up.len() - 1]);
    let (mut best, mut best_a): (Vec<P>, f64) = (Vec::new(), f64::INFINITY);
    for i in 0..hull.len() {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let len = hypot2(b.x - a.x, b.y - a.y);
        if len < 1e-9 {
            continue;
        }
        let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
        let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for q in &hull {
            let (u, v) = (q.x * ux + q.y * uy, -q.x * uy + q.y * ux);
            u0 = mn(u0, u);
            u1 = mx(u1, u);
            v0 = mn(v0, v);
            v1 = mx(v1, v);
        }
        let area = (u1 - u0) * (v1 - v0);
        if area < best_a {
            best_a = area;
            let pp = |u: f64, v: f64| P { x: u * ux - v * uy, y: u * uy + v * ux };
            best = vec![pp(u0, v0), pp(u1, v0), pp(u1, v1), pp(u0, v1)];
        }
    }
    best
}

/// Maske als Lauflängen (abwechselnd 0 und 1, beginnt mit 0) – so klein genug zum Vergleichen
fn runs(m: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let (mut cur, mut n) = (0u8, 0usize);
    for &v in m {
        let v = (v != 0) as u8;
        if v == cur {
            n += 1;
            continue;
        }
        out.push(n);
        cur = v;
        n = 1;
    }
    out.push(n);
    out
}

/// Material erkennen; cur und reference = RGBA-Bytes (w × h × 4)
pub fn detect(cur: &[u8], reference: Option<&[u8]>, job: &Job) -> Value {
    let (w, h) = (job.w, job.h);
    let n = w * h;
    let mm_per_px = job.mm_per_px;
    if n == 0 || cur.len() < n * 4 || reference.is_some_and(|r| r.len() < n * 4) {
        return Value::Null;
    }
    let valid: Vec<u8> = (0..n).map(|i| (cur[i * 4 + 3] > 0 && reference.is_none_or(|r| r[i * 4 + 3] > 0)) as u8).collect();
    let r = mx(1.0, js_round(1.0 / mm_per_px)) as i64;
    let mut feat = vec![0f32; n];
    let mut max = 255.0;
    if let Some(rf) = reference {
        let (mut sc, mut sr, mut k) = (0f64, 0f64, 0f64);
        for i in 0..n {
            if valid[i] != 0 {
                sc += lum(cur, i * 4);
                sr += lum(rf, i * 4);
                k += 1.0;
            }
        }
        let gain = if k != 0.0 && sc > 0.0 { sr / sc } else { 1.0 };
        for i in 0..n {
            if valid[i] == 0 {
                continue;
            }
            let o = i * 4;
            let dr = cur[o] as f64 * gain - rf[o] as f64;
            let dg = cur[o + 1] as f64 * gain - rf[o + 1] as f64;
            let db = cur[o + 2] as f64 * gain - rf[o + 2] as f64;
            feat[i] = (dr * dr + dg * dg + db * db).sqrt() as f32;
        }
        max = 442.0;
    } else {
        for (i, f) in feat.iter_mut().enumerate() {
            *f = lum(cur, i * 4) as f32;
        }
    }
    let feat = blur(&feat, w, h, r);
    let mut thr = otsu(&feat, max, Some(&valid));
    if reference.is_some() {
        thr = mx(thr, 18.0);
    }
    thr *= 1.0 - mx(-50.0, mn(50.0, job.sensitivity)) / 100.0;

    let mut mask = vec![0u8; n];
    if reference.is_some() {
        for i in 0..n {
            mask[i] = (valid[i] != 0 && feat[i] as f64 > thr) as u8;
        }
    } else {
        let (mut edge_bright, mut edge_all) = (0f64, 0f64);
        for x in 0..w {
            for y in [0, h - 1] {
                let i = y * w + x;
                if valid[i] != 0 {
                    edge_all += 1.0;
                    if feat[i] as f64 > thr {
                        edge_bright += 1.0;
                    }
                }
            }
        }
        for y in 0..h {
            for x in [0, w - 1] {
                let i = y * w + x;
                if valid[i] != 0 {
                    edge_all += 1.0;
                    if feat[i] as f64 > thr {
                        edge_bright += 1.0;
                    }
                }
            }
        }
        let bright_is_material = edge_bright < edge_all / 2.0;
        for i in 0..n {
            mask[i] = (valid[i] != 0 && ((feat[i] as f64 > thr) == bright_is_material)) as u8;
        }
    }
    let rr = mx(1.0, js_round(2.0 / mm_per_px)) as i64;
    let mask = morph(&morph(&mask, w, h, rr, true), w, h, rr, false);
    let mask = morph(&morph(&mask, w, h, rr, false), w, h, rr, true);

    let (label, sizes, _) = components(&mask, w, h, 1);
    if sizes.is_empty() {
        return json!({ "w": w, "h": h, "plate": runs(&vec![0; n]), "holes": runs(&vec![0; n]), "corners": [], "coverage": 0,
            "holeCount": 0, "threshold": thr, "usedRef": reference.is_some() });
    }
    let mut big = 0;
    for (i, &s) in sizes.iter().enumerate() {
        if s > sizes[big] {
            big = i;
        }
    }
    let mut plate: Vec<u8> = label.iter().map(|&l| (l == big as i32) as u8).collect();

    let (bl, bs, be) = components(&plate, w, h, 0);
    let min_px = job.min_hole_mm2 / (mm_per_px * mm_per_px);
    let mut holes = vec![0u8; n];
    let is_hole: Vec<bool> = bs.iter().enumerate().map(|(i, &s)| !be[i] && s as f64 >= min_px).collect();
    let hole_count = is_hole.iter().filter(|&&v| v).count();
    for i in 0..n {
        let l = bl[i];
        if l >= 0 && is_hole[l as usize] {
            holes[i] = 1;
        } else if l >= 0 && !be[l as usize] {
            plate[i] = 1;
        }
    }

    let mut edge_pts: Vec<P> = Vec::new();
    let solid = |xx: i64, yy: i64| -> bool {
        !(xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64) && {
            let k = yy as usize * w + xx as usize;
            plate[k] != 0 || holes[k] != 0
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if plate[i] == 0 && holes[i] == 0 {
                continue;
            }
            let (xi, yi) = (x as i64, y as i64);
            if !solid(xi - 1, yi) || !solid(xi + 1, yi) || !solid(xi, yi - 1) || !solid(xi, yi + 1) {
                edge_pts.push(P { x: (x as f64 + 0.5) * mm_per_px, y: (h as f64 - y as f64 - 0.5) * mm_per_px });
            }
        }
    }
    let mut rect = min_area_rect(&edge_pts);
    let mut area = 0.0;
    for i in 0..rect.len() {
        let (a, b) = (rect[i], rect[(i + 1) % rect.len()]);
        area += a.x * b.y - b.x * a.y;
    }
    if area < 0.0 {
        rect.reverse();
    }
    let (mut cov, mut vc) = (0f64, 0f64);
    for i in 0..n {
        if valid[i] != 0 {
            vc += 1.0;
            if plate[i] != 0 {
                cov += 1.0;
            }
        }
    }
    json!({
        "w": w, "h": h, "plate": runs(&plate), "holes": runs(&holes),
        "corners": rect.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>(),
        "coverage": if vc != 0.0 { cov / vc } else { 0.0 }, "holeCount": hole_count, "threshold": thr, "usedRef": reference.is_some(),
    })
}

/// Bytes vom Fenster: erst das Bild mit Material, dann (hasRef) das leere Bett
pub fn run(data: &[u8], job: &Job) -> Value {
    let n4 = job.w * job.h * 4;
    if data.len() < n4 || (job.has_ref && data.len() < 2 * n4) {
        return Value::Null;
    }
    let reference = if job.has_ref { Some(&data[n4..2 * n4]) } else { None };
    detect(&data[..n4], reference, job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        /// Bilder als Lauflängen je Kanal-Wert: [[Wert, Anzahl], …] über alle Bytes
        bytes: Vec<[u32; 2]>,
        want: Value,
    }

    #[test]
    fn same_material_detection_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/materialdetect-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 8, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            let data: Vec<u8> = c.bytes.iter().flat_map(|&[v, k]| std::iter::repeat_n(v as u8, k as usize)).collect();
            if let Some(d) = exact_diff(&run(&data, &job), &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
