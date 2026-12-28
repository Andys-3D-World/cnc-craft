//! BUCHSTABEN-STECKER – Zwilling von `src/letterTopper.ts`: Zierrahmen (Oval, Kreis, Rechteck, Sechseck, Herz; Rand
//! glatt, gewellt, mit Perlen oder doppelt), Halterung (Stab, Loch, Girlande) und das Zeichen, so groß eingepasst, dass
//! es in den Ring hineinragt und alles ein Teil bleibt. Die Schrift kommt fertig gelesen aus dem Fenster.
//!
//! Nur Vergleich beim Einfügen (letterTopperGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat. Runde Rahmen
//! werden nach innen versetzt und vereinfacht – dort können Sinus-Werte in der letzten Stelle andere Punkte behalten
//! (siehe ornament::compare); verglichen wird deshalb mit `compare`. Fälle: `tests/fixtures/lettertopper-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::nameconnect::{bounds, clip_lines, grow, in_region, outline_lines, union, union_many, Bounds, ScoreLine, XY};
use crate::ornament::{area_of, biggest, capsule, exact_diff, round_rect, OrnamentText};
use crate::polyclip::{self, Multi, Op};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TopperOptions {
    pub shape: String,
    pub edge: String,
    pub w: f64,
    pub h: f64,
    pub ring: f64,
    pub mount: String,
    pub stick_w: f64,
    pub stick_l: f64,
    pub hole_d: f64,
    pub thicken: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: TopperOptions,
    pub texts: Vec<OrnamentText>,
}

fn poly(r: &[XY]) -> Multi {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    vec![vec![v]]
}

fn circle(cx: f64, cy: f64, r: f64, n: usize) -> Vec<XY> {
    (0..n).map(|i| [cx + r * cos((i as f64 / n as f64) * PI * 2.0), cy + r * sin((i as f64 / n as f64) * PI * 2.0)]).collect()
}

fn disk(cx: f64, cy: f64, r: f64, n: usize) -> Multi {
    poly(&circle(cx, cy, r, n))
}

fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a, b.clone()])
    } else {
        Ok(a)
    }
}

/// Fläche um d nach innen
fn inset(m: &Multi, d: f64) -> Result<Multi, String> {
    if !(d > 0.0) {
        return Ok(m.clone());
    }
    let b = bounds(m);
    let around = diff(poly(&[[b.x0 - 5.0, b.y0 - 5.0], [b.x1 + 5.0, b.y0 - 5.0], [b.x1 + 5.0, b.y1 + 5.0], [b.x0 - 5.0, b.y1 + 5.0]]), m)?;
    diff(m.clone(), &grow(&around, d, true))
}

/// eine der Formen aus contours.rs (Herz und Sechseck gab es hier schon vorher)
fn own(id: &str) -> bool {
    !matches!(id, "heart" | "hexagon") && crate::contours::ALL.contains(&id)
}

fn outer_shape(o: &TopperOptions) -> Vec<XY> {
    let h = o.h;
    let w = if o.shape == "oval" || o.shape == "square" { o.w } else { h };
    match o.shape.as_str() {
        "square" => {
            let r = round_rect(-w / 2.0, -h / 2.0, w / 2.0, h / 2.0, mn(w, h) * 0.12);
            let ring = &r[0][0];
            ring[..ring.len() - 1].to_vec()
        }
        "hexagon" => (0..6).map(|i| [(h / 2.0) * cos(PI / 2.0 + (i as f64 * PI) / 3.0), (h / 2.0) * sin(PI / 2.0 + (i as f64 * PI) / 3.0)]).collect(),
        "heart" => {
            let pts: Vec<XY> = (0..144)
                .map(|i| {
                    let a = (i as f64 / 144.0) * PI * 2.0;
                    let s = sin(a);
                    [16.0 * s * s * s, 13.0 * cos(a) - 5.0 * cos(2.0 * a) - 2.0 * cos(3.0 * a) - cos(4.0 * a)]
                })
                .collect();
            let b = bounds(&poly(&pts));
            let k = h / (b.y1 - b.y0);
            let cy = (b.y0 + b.y1) / 2.0;
            pts.iter().map(|&[x, y]| [x * k, (y - cy) * k]).collect()
        }
        "circle" => circle(0.0, 0.0, h / 2.0, 120),
        id if own(id) => crate::contours::contour(id, h).unwrap_or_default(),
        _ => (0..120).map(|i| [(w / 2.0) * cos((i as f64 / 120.0) * PI * 2.0), (h / 2.0) * sin((i as f64 / 120.0) * PI * 2.0)]).collect(),
    }
}

/// gleichmäßig verteilte Punkte auf einer geschlossenen Kontur
fn along(r: &[XY], step: f64) -> Vec<XY> {
    let len = r.len();
    let mut l = vec![0.0];
    for i in 1..=len {
        let (p, q) = (r[i % len], r[i - 1]);
        l.push(l[i - 1] + hypot2(p[0] - q[0], p[1] - q[1]));
    }
    let total = l[len];
    let n = mx(6.0, js_round(total / step));
    let mut out = Vec::new();
    let mut seg = 0usize;
    let mut k = 0.0;
    while k < n {
        let s = (k / n) * total;
        while seg + 1 < l.len() && l[seg + 1] < s {
            seg += 1;
        }
        let (a, b) = (r[seg % len], r[(seg + 1) % len]);
        let t = (s - l[seg]) / mx(1e-9, l.get(seg + 1).copied().unwrap_or(f64::NAN) - l[seg]);
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        k += 1.0;
    }
    out
}

/// weitester Schnittpunkt eines Strahls von (0, 0) mit der Kontur
fn ray_hit(r: &[XY], dx: f64, dy: f64) -> XY {
    let mut best = 0.0;
    let n = r.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let ([ax, ay], [bx, by]) = (r[j], r[i]);
        let (ex, ey) = (bx - ax, by - ay);
        let den = dx * ey - dy * ex;
        j = i;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = (ax * ey - ay * ex) / den;
        let u = (ax * dy - ay * dx) / den;
        if t > 0.0 && u >= 0.0 && u <= 1.0 {
            best = mx(best, t);
        }
    }
    [dx * best, dy * best]
}

fn hole_web(r: f64) -> f64 {
    mx(1.5, r * 0.8)
}

pub struct Frame {
    ring: Multi,
    holes: Multi,
    reach: Multi,
    open: Bounds,
    lines: Vec<ScoreLine>,
    /// Mitten der Löcher (Aufhänger, Girlande) und ihr Radius
    hole_at: Vec<XY>,
    hole_r: f64,
}

/// Für die Tests (WebAssembly genhelp_parts): Mitten der Aufhänger-Löcher, ihr Radius und die Öffnung
#[allow(dead_code)]
pub fn frame_holes(o: &TopperOptions) -> Result<(Vec<XY>, f64, Bounds), String> {
    topper_frame(o).map(|f| (f.hole_at, f.hole_r, f.open))
}

fn topper_frame(o: &TopperOptions) -> Result<Frame, String> {
    let ring_w = mx(1.5, mn(o.ring, o.h / 4.0));
    let base = outer_shape(o);
    let outer = poly(&base);
    let opening = inset(&outer, ring_w)?;
    let mut parts: Vec<Multi> = vec![diff(outer.clone(), &opening)?];
    let mut holes: Vec<Multi> = Vec::new();
    let mut lines: Vec<ScoreLine> = Vec::new();
    let mut hole_at: Vec<XY> = Vec::new();
    let hole_r = mx(0.5, o.hole_d / 2.0);
    let r_out = hole_r + hole_web(hole_r);
    if o.mount == "stick" {
        let sw = mx(2.0, o.stick_w) / 2.0;
        let bot = ray_hit(&base, 0.0, -1.0)[1];
        let l = mx(5.0, o.stick_l);
        let tip = mn(l * 0.4, sw * 3.0);
        parts.push(poly(&[[-sw, bot + ring_w * 0.6], [-sw, bot - l + tip], [0.0, bot - l], [sw, bot - l + tip], [sw, bot + ring_w * 0.6]]));
    } else if o.mount == "hole" || o.mount == "garland" {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let dirs: Vec<XY> = if o.mount == "hole" { vec![[0.0, 1.0]] } else { vec![[-s, s], [s, s]] };
        for [dx, dy] in dirs {
            let p = ray_hit(&base, dx, dy);
            let c = [p[0] + dx * r_out * 0.25, p[1] + dy * r_out * 0.25];
            parts.push(disk(c[0], c[1], r_out, 48));
            holes.push(disk(c[0], c[1], hole_r, 48));
            hole_at.push(c);
        }
    }
    if o.edge == "scallop" || o.edge == "beads" {
        let rb = mx(if o.edge == "beads" { 2.2 } else { 1.4 }, ring_w * 0.55);
        for [x, y] in along(&base, rb * 2.05) {
            let h = hypot2(x, y);
            let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
            let (cx, cy) = (x + (x / l) * rb * 0.2, y + (y / l) * rb * 0.2);
            parts.push(disk(cx, cy, rb, 24));
            if o.edge == "beads" && hole_at.iter().all(|&[hx, hy]| hypot2(cx - hx, cy - hy) > r_out + rb) {
                holes.push(disk(cx, cy, rb * 0.36, 16));
            }
        }
    } else if o.edge == "double" {
        lines = outline_lines(&inset(&outer, ring_w / 2.0)?);
    } else if matches!(o.edge.as_str(), "spikes" | "leaves" | "hearts") {
        // Jahreszeiten-Ränder: kleine Zacken (Sonne, Sterne), Blätter oder Herzen, nach außen gerichtet
        let rb = mx(2.0, ring_w * 0.7);
        let step = match o.edge.as_str() {
            "spikes" => rb * 1.9,
            "leaves" => rb * 1.7,
            _ => rb * 2.3,
        };
        for [x, y] in along(&base, step) {
            let h = hypot2(x, y);
            let l = if h == 0.0 || h.is_nan() { 1.0 } else { h };
            let (nx, ny) = (x / l, y / l);
            let (tx, ty) = (-ny, nx);
            let at = |u: f64, v: f64| [x + nx * u + tx * v, y + ny * u + ty * v];
            let pts: Vec<XY> = match o.edge.as_str() {
                "spikes" => vec![at(-rb * 0.6, -rb), at(rb * 1.7, 0.0), at(-rb * 0.6, rb)],
                "leaves" => (0..28)
                    .map(|i| {
                        let a = i as f64 / 28.0 * std::f64::consts::TAU;
                        let (c, sn) = (a.cos(), a.sin());
                        at(rb * 0.5 + rb * 1.25 * c, rb * 0.6 * sn * sn.abs().sqrt())
                    })
                    .collect(),
                _ => (0..40)
                    .map(|i| {
                        let t = i as f64 / 40.0 * std::f64::consts::TAU;
                        let st = t.sin();
                        let (hx, hy) = (16.0 * st * st * st, 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
                        let k = rb * 1.15 / 16.0;
                        // aufrecht (nicht gedreht), etwas nach außen versetzt
                        [x + nx * rb * 0.5 + hx * k, y + ny * rb * 0.5 + (hy + 2.0) * k]
                    })
                    .collect(),
            };
            parts.push(poly(&pts));
        }
    }
    let ring = union_many(&parts);
    let ob = bounds(&opening);
    Ok(Frame { ring, holes: union(&holes)?, reach: inset(&outer, ring_w * 0.55)?, open: ob, lines, hole_at, hole_r })
}

/// Einzellinien zu Stegen mit runden Enden verdicken
fn strokes(lines: &[ScoreLine], w: f64) -> Multi {
    let mut parts = Vec::new();
    for l in lines {
        let n = l.pts.len();
        let end = n + usize::from(l.closed);
        for i in 1..end {
            let (a, b) = (l.pts[i - 1], l.pts[i % n]);
            if hypot2(b[0] - a[0], b[1] - a[1]) > 1e-6 {
                parts.push(capsule(a, b, w));
            }
        }
    }
    union_many(&parts)
}

struct Built {
    cut: Multi,
    dropped: usize,
    letter: Multi,
}

fn topper(f: &Frame, o: &TopperOptions, text: &OrnamentText) -> Result<Value, String> {
    let ring_w = mx(1.5, mn(o.ring, o.h / 4.0));
    let ov = ring_w * 0.45;
    let mut lb = bounds(&text.area);
    for l in &text.lines {
        for &[x, y] in &l.pts {
            lb.x0 = mn(lb.x0, x);
            lb.x1 = mx(lb.x1, x);
            lb.y0 = mn(lb.y0, y);
            lb.y1 = mx(lb.y1, y);
        }
    }
    let (mxx, my, lx, ly) = ((f.open.x0 + f.open.x1) / 2.0, (f.open.y0 + f.open.y1) / 2.0, (lb.x0 + lb.x1) / 2.0, (lb.y0 + lb.y1) / 2.0);
    // bei Formen wie der Katze sitzt das Zeichen an der breitesten Stelle
    let (mxx, my) = if own(&o.shape) { (0.0, 0.0) } else { (mxx, my) };
    let tf = |k: f64, [x, y]: XY| -> XY { [mxx + (x - lx) * k, my + (y - ly) * k] };
    let sw = mx(1.5, o.h * 0.045);
    let build = |k: f64| -> Result<Built, String> {
        let mut letter: Multi = Vec::new();
        if k > 0.0 {
            letter = text.area.iter().map(|p| p.iter().map(|r| r.iter().map(|&q| tf(k, q)).collect()).collect()).collect();
            if !text.lines.is_empty() {
                let ls: Vec<ScoreLine> = text.lines.iter().map(|l| ScoreLine { closed: l.closed, pts: l.pts.iter().map(|&q| tf(k, q)).collect() }).collect();
                letter = union(&[letter, strokes(&ls, sw)])?;
            }
            if o.thicken > 0.0 {
                letter = grow(&letter, o.thicken, true);
            }
            letter = if letter.is_empty() { Vec::new() } else { polyclip::run(Op::Intersection, &[letter, f.reach.clone()])? };
        }
        let mut cut = diff(union(&[f.ring.clone(), letter.clone()])?, &f.holes)?;
        let mut dropped = 0;
        if cut.len() > 1 {
            dropped = cut.len() - 1;
            cut = biggest(&cut);
        }
        Ok(Built { cut, dropped, letter })
    };
    let mut best = build(0.0)?;
    if lb.x1 > lb.x0 || lb.y1 > lb.y0 {
        let ow = f.open.x1 - f.open.x0 + 2.0 * ov;
        let oh = f.open.y1 - f.open.y0 + 2.0 * ov;
        let k_max = mn(if lb.y1 > lb.y0 { oh / (lb.y1 - lb.y0) } else { f64::INFINITY }, if lb.x1 > lb.x0 { ow / (lb.x1 - lb.x0) } else { f64::INFINITY });
        let pad = o.thicken + if text.lines.is_empty() { 0.0 } else { sw / 2.0 };
        let mut pts: Vec<XY> = text.area.iter().flat_map(|p| p.iter().flat_map(|r| r.iter().copied())).collect();
        pts.extend(text.lines.iter().flat_map(|l| l.pts.iter().copied()));
        let step = mx(1.0, (pts.len() as f64 / 400.0).floor()) as usize;
        let sample: Vec<XY> = pts.iter().enumerate().filter(|(i, _)| i % step == 0).map(|(_, &q)| q).collect();
        let fits = |k: f64| {
            sample.iter().all(|&q| {
                let [x, y] = tf(k, q);
                if pad != 0.0 && !pad.is_nan() {
                    [[0.0, 0.0], [pad, 0.0], [-pad, 0.0], [0.0, pad], [0.0, -pad]].iter().all(|&[a, b]| in_region(&f.reach, x + a, y + b))
                } else {
                    in_region(&f.reach, x, y)
                }
            })
        };
        let (mut lo, mut hi) = (0.0, k_max);
        if fits(hi) {
            lo = hi;
        } else {
            for _ in 0..24 {
                let m = (lo + hi) / 2.0;
                if fits(m) {
                    lo = m;
                } else {
                    hi = m;
                }
            }
        }
        let first = lo * 1.02;
        best = build(if first == 0.0 || first.is_nan() { k_max } else { first })?;
        let mut k = lo * 1.08;
        while best.dropped > 0 && k < k_max {
            best = build(k)?;
            k *= 1.06;
        }
        if best.dropped > 0 {
            let r = build(k_max)?;
            if r.dropped <= best.dropped {
                best = r;
            }
        }
    }
    let lines = if f.lines.is_empty() { Vec::new() } else { clip_lines(&f.lines, &diff(best.cut.clone(), &grow(&best.letter, 0.6, false))?, 0.2) };
    let b = bounds(&best.cut);
    Ok(json!({ "cut": best.cut, "lines": lines, "pieces": best.cut.len(), "dropped": best.dropped, "w": b.x1 - b.x0, "h": b.y1 - b.y0 }))
}

/// alle Stecker eines Auftrags (ein Rahmen, je Zeichen ein Stecker)
pub fn run(job: &Job) -> Result<Value, String> {
    let f = topper_frame(&job.o)?;
    let mut out = Vec::new();
    for t in &job.texts {
        out.push(topper(&f, &job.o, t)?);
    }
    Ok(Value::Array(out))
}

/// Vergleich mit dem Ergebnis des Fensters: eckige Rahmen Punkt für Punkt; runde Rahmen (Oval, Kreis, Herz) nach Teilen,
/// Ringen, Größe auf 0,3 mm, Fläche auf 1 % (mindestens 1 mm²) und Anzahl Linien – siehe Kopf der Datei
pub fn compare(o: &TopperOptions, got: &Value, want: &Value) -> Option<String> {
    let round = matches!(o.shape.as_str(), "oval" | "circle" | "heart");
    if !round || !got.is_array() || !want.is_array() {
        return exact_diff(got, want, "");
    }
    let (g, w) = (got.as_array().unwrap(), want.as_array().unwrap());
    if g.len() != w.len() {
        return Some(format!("{} vs {} toppers", g.len(), w.len()));
    }
    for (i, (a, b)) in g.iter().zip(w).enumerate() {
        for k in ["pieces", "dropped"] {
            if exact_diff(&a[k], &b[k], k).is_some() {
                return Some(format!("[{i}].{k}: {} vs {}", a[k], b[k]));
            }
        }
        for k in ["w", "h"] {
            let (x, y) = (a[k].as_f64().unwrap_or(f64::NAN), b[k].as_f64().unwrap_or(f64::NAN));
            if !((x - y).abs() <= 0.3) {
                return Some(format!("[{i}].{k}: {x} vs {y}"));
            }
        }
        let (ra, rb) = (a["cut"].as_array().map_or(0, |v| v.len()), b["cut"].as_array().map_or(0, |v| v.len()));
        if ra != rb {
            return Some(format!("[{i}].cut: {ra} vs {rb} parts"));
        }
        let (x, y) = (area_of(&a["cut"]), area_of(&b["cut"]));
        if !((x - y).abs() <= mx(1.0, 0.01 * y.abs())) {
            return Some(format!("[{i}].cut: area {x} vs {y}"));
        }
        let (la, lw) = (a["lines"].as_array().map_or(0, |v| v.len()), b["lines"].as_array().map_or(0, |v| v.len()));
        if la != lw {
            return Some(format!("[{i}].lines: {la} vs {lw}"));
        }
    }
    None
}

/// Für das Fenster: selbst rechnen und vergleichen (null = gleich)
pub fn check(job: &Job, want: &Value) -> Value {
    let got = run(job).unwrap_or_else(|e| json!({ "err": e }));
    match compare(&job.o, &got, want) {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn same_letter_toppers_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("lettertopper-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 25);
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = run(&job).unwrap_or_else(|e| json!({ "err": e }));
            let name = format!("{}", c["name"]);
            // im Test alle Punkt für Punkt (der lockere Vergleich für runde Rahmen ist für das Fenster, dessen Sinus anders rechnen kann)
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{name}");
            assert_eq!(compare(&job.o, &got, &c["want"]), None, "{name}");
            // das Fenster übernimmt das Ergebnis aus Rust: dieselben Felder wie im Fenster
            assert_eq!(crate::ornament::same_keys(&got, &c["want"], ""), None, "{name}: fields");
        }
        println!("{} letter toppers the same as letterTopper.ts, all point for point", cases.len());
    }

    fn area_of(m: &Multi) -> f64 {
        m.iter()
            .flat_map(|p| p.iter().enumerate().map(|(i, r)| {
                let a: f64 = r.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>().abs() / 2.0;
                if i == 0 { a } else { -a }
            }))
            .sum()
    }

    /// the season edges (spikes, leaves, hearts) grow from the ring and stay one piece with it, on every frame shape
    #[test]
    fn season_edges_stay_one_piece() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("lettertopper-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let base: Job = serde_json::from_value(cases[0]["job"].clone()).unwrap();
        for shape in ["oval", "circle", "square", "hexagon", "heart"] {
            let mut plain = base.o.clone();
            plain.shape = shape.into();
            plain.edge = "plain".into();
            let area0 = area_of(&topper_frame(&plain).unwrap().ring);
            for edge in ["spikes", "leaves", "hearts"] {
                let mut o = plain.clone();
                o.edge = edge.into();
                let f = topper_frame(&o).unwrap();
                assert_eq!(f.ring.len(), 1, "{shape} {edge}: one piece");
                assert!(area_of(&f.ring) > area0 * 1.05, "{shape} {edge}: edge adds material");
            }
        }
    }
    /// the letter hangs in every shape, nothing falls out
    #[test]
    fn toppers_in_every_other_shape() {
        let t = 12.0;
        let letter = vec![vec![[0.0, 0.0], [t, 0.0], [t, 60.0], [0.0, 60.0]], vec![[0.0, 48.0], [40.0, 48.0], [40.0, 60.0], [0.0, 60.0]]];
        let text = OrnamentText { area: polyclip::run(Op::Union, &letter.iter().map(|r| poly(r)).collect::<Vec<_>>()).unwrap(), ..Default::default() };
        for shape in crate::contours::ALL.iter().filter(|s| own(s)) {
            for mount in ["none", "stick", "hole"] {
                let o = TopperOptions { shape: shape.to_string(), mount: mount.into(), edge: "plain".into(), w: 80.0, h: 80.0, ring: 5.0, stick_w: 4.0, stick_l: 80.0, hole_d: 4.0, thicken: 0.0 };
                let f = topper_frame(&o).unwrap();
                let r = topper(&f, &o, &text).unwrap();
                assert_eq!((r["pieces"].as_u64(), r["dropped"].as_u64()), (Some(1), Some(0)), "{shape} {mount}");
            }
        }
    }
}
