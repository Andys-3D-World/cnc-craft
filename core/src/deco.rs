//! ZIER-FRÄSEN – Zwilling von `src/deco/texture.ts` (makeTexture: Fläche mit Linien oder Punkten füllen) und
//! `src/deco/ridge.ts` (erhabene Schrift mit Grat: Verschachtelung, größter Innenabstand, Tiefenplan, Höhe am Rand).
//!
//! Flächen über polyclip.rs (xor) und joints.rs (Versatz). Folgt dem TypeScript Zeile für Zeile.
//! Dazu `src/deco/moulding.ts` (Profilleiste entlang einer Bahn: Querschnitt, Bahnen mit Tiefe, Versatz offener Linien,
//! die G-Code-Zeilen). Die Form des Fräsers kommt aus carvesim.rs (wie profile in view3d/carveSim.ts).
//! Nur Vergleich: was eingefügt oder geladen wird, bestimmt weiter das Fenster (ui/decoDialogs.ts).
//! Gemeinsame Fälle: `tests/fixtures/deco-cases.json.gz`.

use crate::carvesim::{profile as cutter_profile, Tool};
use crate::gcodesim::{hypot2, mn, mx};
use crate::joints::offset_area;
use crate::jsmath::{self, js_num, js_round, to_fixed};
use crate::polyoffset::offset_polygon;
use std::collections::HashMap;
use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::point_in_poly;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::f64::consts::{PI, SQRT_2};

const MAX_PIECES: usize = 12000;

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}
fn p(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

#[derive(Deserialize, Clone, Debug)]
pub struct TextureOpts {
    pub kind: String,
    #[serde(deserialize_with = "nan_num")]
    pub spacing: f64,
    #[serde(deserialize_with = "nan_num")]
    pub angle: f64,
    #[serde(deserialize_with = "nan_num")]
    pub inset: f64,
    #[serde(deserialize_with = "nan_num")]
    pub seed: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Line {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Texture {
    pub lines: Vec<Line>,
    pub dots: Vec<Pt>,
    pub too_many: bool,
}

/// Fläche aus Konturen, um inset verkleinert
fn region_of(loops: &[Vec<Pt>], inset: f64) -> Result<Multi, String> {
    let rings: Vec<Multi> = loops
        .iter()
        .filter(|l| l.len() >= 3)
        .map(|l| {
            let mut r: Vec<[f64; 2]> = l.iter().map(|q| [q.x, q.y]).collect();
            r.push([l[0].x, l[0].y]);
            vec![vec![r]]
        })
        .collect();
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    let m = polyclip::run(Op::Xor, &rings)?;
    if inset > 1e-6 {
        offset_area(&m, -inset)
    } else {
        Ok(m)
    }
}

#[derive(Clone, Copy)]
struct Seg {
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
}

struct Region {
    segs: Vec<Seg>,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}
impl Region {
    fn new(m: &Multi) -> Region {
        let mut r = Region { segs: vec![], x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
        for poly in m {
            for ring in poly {
                for i in 0..ring.len().saturating_sub(1) {
                    let ([ax, ay], [bx, by]) = (ring[i], ring[i + 1]);
                    r.segs.push(Seg { ax, ay, bx, by });
                    r.x0 = mn(r.x0, ax);
                    r.x1 = mx(r.x1, ax);
                    r.y0 = mn(r.y0, ay);
                    r.y1 = mx(r.y1, ay);
                }
            }
        }
        r
    }
    fn has(&self, x: f64, y: f64) -> bool {
        let mut c = false;
        for s in &self.segs {
            if (s.ay > y) != (s.by > y) && x < (s.bx - s.ax) * (y - s.ay) / (s.by - s.ay) + s.ax {
                c = !c;
            }
        }
        c
    }
    /// Stücke eines Linienzugs, die in der Fläche liegen
    fn clip(&self, line: &[Pt]) -> Vec<Vec<Pt>> {
        let mut out: Vec<Vec<Pt>> = vec![];
        let mut cur: Vec<Pt> = vec![];
        fn flush(cur: &mut Vec<Pt>, out: &mut Vec<Vec<Pt>>) {
            if cur.len() > 1 {
                out.push(std::mem::take(cur));
            } else {
                cur.clear();
            }
        }
        for i in 0..line.len().saturating_sub(1) {
            let (a, b) = (line[i], line[i + 1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let (x0, x1, y0, y1) = (mn(a.x, b.x), mx(a.x, b.x), mn(a.y, b.y), mx(a.y, b.y));
            if x1 < self.x0 || x0 > self.x1 || y1 < self.y0 || y0 > self.y1 {
                flush(&mut cur, &mut out);
                continue;
            }
            let mut ts = vec![0.0, 1.0];
            for s in &self.segs {
                if mx(s.ax, s.bx) < x0 || mn(s.ax, s.bx) > x1 || mx(s.ay, s.by) < y0 || mn(s.ay, s.by) > y1 {
                    continue;
                }
                let (ex, ey) = (s.bx - s.ax, s.by - s.ay);
                let den = dx * ey - dy * ex;
                if den.abs() < 1e-12 {
                    continue;
                }
                let t = ((s.ax - a.x) * ey - (s.ay - a.y) * ex) / den;
                let u = ((s.ax - a.x) * dy - (s.ay - a.y) * dx) / den;
                if t > 1e-9 && t < 1.0 - 1e-9 && u >= -1e-9 && u <= 1.0 + 1e-9 {
                    ts.push(t);
                }
            }
            ts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
            for k in 0..ts.len() - 1 {
                if ts[k + 1] - ts[k] < 1e-9 {
                    continue;
                }
                let m = (ts[k] + ts[k + 1]) / 2.0;
                if !self.has(a.x + dx * m, a.y + dy * m) {
                    flush(&mut cur, &mut out);
                    continue;
                }
                if cur.is_empty() {
                    cur.push(p(a.x + dx * ts[k], a.y + dy * ts[k]));
                }
                cur.push(p(a.x + dx * ts[k + 1], a.y + dy * ts[k + 1]));
            }
        }
        flush(&mut cur, &mut out);
        out
    }
}

/// Zufall, der bei gleichem Startwert gleich bleibt
fn rng(seed: f64) -> impl FnMut() -> f64 {
    let mut s = (js_round(seed).abs() % 2147483646.0) + 1.0;
    move || {
        s = (s * 16807.0) % 2147483647.0;
        s / 2147483647.0
    }
}

fn len(v: &[Pt]) -> f64 {
    (1..v.len()).fold(0.0, |s, i| s + hypot2(v[i].x - v[i - 1].x, v[i].y - v[i - 1].y))
}

/// `x % 2 ? … : …` für ganze Zahlen (auch negative)
fn odd(i: i64) -> bool {
    i % 2 != 0
}

pub fn make_texture(loops: &[Vec<Pt>], o: &TextureOpts) -> Result<Texture, String> {
    let mut out = Texture::default();
    let sp = mx(0.05, o.spacing);
    let m = region_of(loops, o.inset)?;
    if m.is_empty() {
        return Ok(out);
    }
    let rg = Region::new(&m);
    let (cx, cy) = ((rg.x0 + rg.x1) / 2.0, (rg.y0 + rg.y1) / 2.0);
    let rad = hypot2(rg.x1 - rg.x0, rg.y1 - rg.y0) / 2.0 + sp * 3.0;
    let a = (o.angle * PI) / 180.0;
    let (ca, sa) = (jsmath::cos(a), jsmath::sin(a));
    let w = |u: f64, v: f64, ang: f64| -> Pt {
        let has_ang = ang != 0.0 && !ang.is_nan();
        let (c, s) = if has_ang { (jsmath::cos(a + ang), jsmath::sin(a + ang)) } else { (ca, sa) };
        p(cx + u * c - v * s, cy + u * s + v * c)
    };
    let mut flip = false;
    let mut add = |out: &mut Texture, line: Vec<Pt>| {
        if out.too_many {
            return;
        }
        let mut parts: Vec<Vec<Pt>> = rg.clip(&line).into_iter().filter(|q| len(q) > sp * 0.05).collect();
        // abwechselnd hin und zurück: kurze Wege
        if flip {
            parts.reverse();
            for q in parts.iter_mut() {
                q.reverse();
            }
        }
        flip = !flip;
        for pts in parts {
            out.lines.push(Line { pts, closed: false });
        }
        if out.lines.len() > MAX_PIECES {
            out.too_many = true;
        }
    };
    let n = (rad / sp).ceil();
    if n > 4000.0 {
        out.too_many = true;
        return Ok(out);
    }
    let ni = n as i64;
    let straight = |out: &mut Texture, add: &mut dyn FnMut(&mut Texture, Vec<Pt>), ang: f64| {
        for k in -ni..=ni {
            let kf = k as f64;
            add(out, vec![w(-rad, kf * sp, ang), w(rad, kf * sp, ang)]);
        }
    };
    match o.kind.as_str() {
        "lines" => straight(&mut out, &mut add, 0.0),
        "cross" => {
            straight(&mut out, &mut add, 0.0);
            straight(&mut out, &mut add, PI / 2.0);
        }
        "diamond" => {
            straight(&mut out, &mut add, PI / 6.0);
            straight(&mut out, &mut add, -PI / 6.0);
        }
        "waves" => {
            let step = sp / 4.0;
            for k in -ni - 1..=ni + 1 {
                let kf = k as f64;
                let mut l = vec![];
                let mut u = -rad;
                while u <= rad + 1e-9 {
                    l.push(w(u, kf * sp + jsmath::sin(u / (sp * 4.0) * 2.0 * PI) * sp * 0.8, 0.0));
                    u += step;
                }
                add(&mut out, l);
            }
        }
        "zigzag" => {
            for k in -ni - 1..=ni + 1 {
                let kf = k as f64;
                let l: Vec<Pt> = (-ni..=ni).map(|i| w(i as f64 * sp, kf * sp + if odd(i) { sp / 2.0 } else { -sp / 2.0 }, 0.0)).collect();
                add(&mut out, l);
            }
        }
        "brick" => {
            straight(&mut out, &mut add, 0.0);
            let l = sp * 2.2;
            let q = (rad / l).ceil() as i64 + 1;
            for k in -ni..ni {
                for i in -q..=q {
                    let u = (i as f64 + if odd(k) { 0.5 } else { 0.0 }) * l;
                    add(&mut out, vec![w(u, k as f64 * sp, 0.0), w(u, (k + 1) as f64 * sp, 0.0)]);
                }
            }
        }
        "hex" => {
            // Wabenlinien: Zickzack-Reihen und die senkrechten Stege dazwischen
            let s = sp / 3f64.sqrt();
            let q = (rad / sp).ceil() as i64 + 2;
            let rows = (rad / (1.5 * s)).ceil() as i64 + 2;
            for j in -rows..=rows {
                let y = j as f64 * 1.5 * s;
                let off = if odd(j) { sp / 2.0 } else { 0.0 };
                let mut l = vec![];
                for i in -q..=q {
                    let fi = i as f64;
                    l.push(w(off + fi * sp - sp / 2.0, y, 0.0));
                    l.push(w(off + fi * sp, y + s / 2.0, 0.0));
                }
                add(&mut out, l);
                for i in -q..=q {
                    let fi = i as f64;
                    add(&mut out, vec![w(off + fi * sp, y + s / 2.0, 0.0), w(off + fi * sp, y + 1.5 * s, 0.0)]);
                }
            }
        }
        "scales" => {
            let r = sp;
            let q = (rad / (2.0 * r)).ceil() as i64 + 1;
            let rows = (rad / r).ceil() as i64 + 2;
            for j in -rows..=rows {
                for i in -q..=q {
                    let u = (i as f64 + if odd(j) { 0.5 } else { 0.0 }) * 2.0 * r;
                    let v = j as f64 * r;
                    let l: Vec<Pt> = (0..=12).map(|t| {
                        let ang = PI + PI * t as f64 / 12.0;
                        w(u + r * jsmath::cos(ang), v + r * jsmath::sin(ang), 0.0)
                    }).collect();
                    add(&mut out, l);
                }
            }
        }
        "basket" => {
            // Korbgeflecht: Felder mit je drei Linien, abwechselnd längs und quer
            let c = sp * 3.0;
            let q = (rad / c).ceil() as i64 + 1;
            for j in -q..=q {
                for i in -q..=q {
                    for k in 0..3 {
                        let d = (k as f64 + 0.5) * sp;
                        let (fi, fj) = (i as f64, j as f64);
                        let l = if odd(i + j) {
                            vec![w(fi * c + d, fj * c + sp * 0.15, 0.0), w(fi * c + d, (fj + 1.0) * c - sp * 0.15, 0.0)]
                        } else {
                            vec![w(fi * c + sp * 0.15, fj * c + d, 0.0), w((fi + 1.0) * c - sp * 0.15, fj * c + d, 0.0)]
                        };
                        add(&mut out, l);
                    }
                }
            }
        }
        "rays" => {
            let nr = mx(4.0, mn(720.0, js_round(2.0 * PI * rad / sp / 2.0)));
            let mut k = 0.0;
            while k < nr {
                let t = 2.0 * PI * k / nr;
                let r0 = mn(sp, rad * 0.1);
                add(&mut out, vec![w(r0 * jsmath::cos(t), r0 * jsmath::sin(t), 0.0), w(rad * jsmath::cos(t), rad * jsmath::sin(t), 0.0)]);
                k += 1.0;
            }
        }
        "rings" => {
            let mut area = m.clone();
            let mut k = 0;
            while k < 2000 && !area.is_empty() {
                for poly in &area {
                    for ring in poly {
                        out.lines.push(Line { pts: ring[..ring.len().saturating_sub(1)].iter().map(|&[x, y]| p(x, y)).collect(), closed: true });
                    }
                }
                if out.lines.len() > MAX_PIECES {
                    out.too_many = true;
                    break;
                }
                area = offset_area(&area, -sp)?;
                k += 1;
            }
        }
        "dots" | "hammer" => {
            let seed = if o.seed == 0.0 || o.seed.is_nan() { 1.0 } else { o.seed };
            let mut rand = rng(seed);
            let (hx, hy) = (sp, sp * 3f64.sqrt() / 2.0);
            let q = (rad / hx).ceil() + 1.0;
            let rows = (rad / hy).ceil() + 1.0;
            if q * rows * 4.0 > 200_000.0 {
                out.too_many = true;
            } else {
                let (qi, ri) = (q as i64, rows as i64);
                for j in -ri..=ri {
                    for i in -qi..=qi {
                        let mut u = (i as f64 + if odd(j) { 0.5 } else { 0.0 }) * hx;
                        let mut v = j as f64 * hy;
                        if o.kind == "hammer" {
                            u += (rand() - 0.5) * hx * 0.8;
                            v += (rand() - 0.5) * hy * 0.8;
                        }
                        let q = w(u, v, 0.0);
                        if rg.has(q.x, q.y) {
                            out.dots.push(q);
                        }
                        if out.dots.len() > MAX_PIECES {
                            out.too_many = true;
                            return Ok(out);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

// ---------- erhabene Schrift mit Grat ----------

fn xy(l: &[Pt]) -> Vec<[f64; 2]> {
    l.iter().map(|q| [q.x, q.y]).collect()
}

/// Verschachtelung je Kontur: gerade = Buchstabe, ungerade = Loch darin
pub fn nesting(loops: &[Vec<Pt>]) -> Vec<usize> {
    let polys: Vec<Vec<[f64; 2]>> = loops.iter().map(|l| xy(l)).collect();
    loops
        .iter()
        .enumerate()
        .map(|(i, l)| (0..loops.len()).filter(|&j| j != i && l.first().is_some_and(|f| point_in_poly(f.x, f.y, &polys[j]))).count())
        .collect()
}

/// Größter Abstand eines Punktes in der Fläche zum Rand (halbe Strichbreite an der dicksten Stelle), auf ~1 % genau
pub fn inradius(loops: &[Vec<Pt>]) -> f64 {
    let mut segs: Vec<[f64; 4]> = vec![];
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for l in loops {
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            segs.push([a.x, a.y, b.x, b.y]);
            x0 = mn(x0, a.x);
            x1 = mx(x1, a.x);
            y0 = mn(y0, a.y);
            y1 = mx(y1, a.y);
        }
    }
    if segs.is_empty() {
        return 0.0;
    }
    // Abstand zum Rand, innen positiv
    let dist = |x: f64, y: f64| -> f64 {
        let (mut d2, mut inside) = (f64::INFINITY, false);
        for &[ax, ay, bx, by] in &segs {
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { mx(0.0, mn(1.0, ((x - ax) * dx + (y - ay) * dy) / l2)) } else { 0.0 };
            let (ex, ey) = (x - ax - t * dx, y - ay - t * dy);
            d2 = mn(d2, ex * ex + ey * ey);
            if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
                inside = !inside;
            }
        }
        if inside {
            d2.sqrt()
        } else {
            -d2.sqrt()
        }
    };
    // Vierteilung: nur Felder weiter zerlegen, in denen noch ein größerer Wert liegen kann
    let size = mx(x1 - x0, y1 - y0);
    let small = mn(x1 - x0, y1 - y0);
    let small = if small == 0.0 || small.is_nan() { size } else { small };
    let n = mx(2.0, mn(24.0, (size / mx(1e-6, small) * 4.0).ceil()));
    let h = size / n / 2.0;
    struct C {
        x: f64,
        y: f64,
        h: f64,
        d: f64,
    }
    let mut list: Vec<C> = vec![];
    let mut best = 0.0;
    let push = |list: &mut Vec<C>, best: &mut f64, x: f64, y: f64, hh: f64| {
        let d = dist(x, y);
        *best = mx(*best, d);
        if d + hh * SQRT_2 > *best * 1.01 + 1e-4 {
            list.push(C { x, y, h: hh, d });
        }
    };
    let mut i = 0.0;
    while i * 2.0 * h < x1 - x0 {
        let mut j = 0.0;
        while j * 2.0 * h < y1 - y0 {
            push(&mut list, &mut best, x0 + (2.0 * i + 1.0) * h, y0 + (2.0 * j + 1.0) * h, h);
            j += 1.0;
        }
        i += 1.0;
    }
    let mut guard = 0;
    while !list.is_empty() && guard < 60000 {
        let c = list.pop().unwrap();
        guard += 1;
        if c.d + c.h * SQRT_2 <= best * 1.01 + 1e-4 {
            continue;
        }
        let q = c.h / 2.0;
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                push(&mut list, &mut best, c.x + sx * q, c.y + sy * q, q);
            }
        }
    }
    best
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RidgeOpts {
    #[serde(deserialize_with = "nan_num")]
    pub angle: f64,
    #[serde(deserialize_with = "nan_num")]
    pub tip_dia: f64,
    #[serde(deserialize_with = "nan_num")]
    pub tool_dia: f64,
    #[serde(deserialize_with = "nan_num")]
    pub max_depth: f64,
}

fn ridge_tan(angle: f64) -> f64 {
    jsmath::tan(mx(10.0, mn(170.0, angle)) / 2.0 * PI / 180.0)
}

/// Tiefe, bei der die Flächen sich in der Mitte treffen (full); depth = wirklich gefräst; flat = oben flach; coneLimit
pub fn ridge_depth(inr: f64, o: &RidgeOpts) -> Value {
    let tan = ridge_tan(o.angle);
    let tip = mx(0.0, o.tip_dia) / 2.0;
    let full = mx(0.0, inr - tip) / tan;
    let cone = mx(0.0, o.tool_dia / 2.0 - tip) / tan;
    let depth = mn(mn(full, o.max_depth), cone);
    json!({ "depth": depth, "full": full, "flat": 2.0 * mx(0.0, inr - tip - depth * tan), "coneLimit": cone < mn(full, o.max_depth) - 1e-6 })
}

/// Höhe der Fläche im Abstand d vom Rand (0 = Oberseite) – für die Vorschau (ridge_curve) und die Tests
pub fn ridge_height(d: f64, depth: f64, angle: f64, tip_dia: f64) -> f64 {
    let tan = ridge_tan(angle);
    mn(0.0, -depth + mx(0.0, d - mx(0.0, tip_dia) / 2.0) / tan)
}

/// Was das Fenster vor dem Einfügen hat: Verschachtelung, größter Innenabstand, Tiefenplan
pub fn ridge_plan(loops: &[Vec<Pt>], o: &RidgeOpts) -> Value {
    let inr = inradius(loops);
    json!({ "nest": nesting(loops), "inr": inr, "plan": ridge_depth(inr, o) })
}

// ---------- Profilleiste entlang einer Bahn ----------

const STANDING: [&str; 2] = ["groove", "bead"];

/// Höhe des Querschnitts bei u (0…W)
pub fn profile_z(kind: &str, u: f64, w: f64, h: f64) -> f64 {
    if u < 0.0 {
        return 0.0;
    }
    if u > w {
        return if STANDING.contains(&kind) { 0.0 } else { -h };
    }
    let q = |x: f64| mx(0.0, 1.0 - x * x).sqrt();
    let t = u / w;
    match kind {
        "chamfer" => -h * t,
        "cove" => -h * q(1.0 - t),
        "round" => -h + h * q(t),
        "ogee" => {
            if t < 0.5 {
                -h / 2.0 * (1.0 - q(2.0 * t))
            } else {
                -h / 2.0 - h / 2.0 * q(1.0 - (2.0 * t - 1.0))
            }
        }
        "steps" => {
            if t < 0.5 {
                -h / 2.0
            } else {
                -h
            }
        }
        "double" => {
            if t < 0.5 {
                -h / 2.0 * (1.0 - q(2.0 * t))
            } else {
                -h / 2.0 - h / 2.0 * (1.0 - q(2.0 * t - 1.0))
            }
        }
        "groove" => -h * q(2.0 * t - 1.0),
        "bead" => -h * (1.0 - q(2.0 * t - 1.0)),
        _ => f64::NAN,
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MouldOpts {
    pub kind: String,
    #[serde(deserialize_with = "nan_num")]
    pub width: f64,
    #[serde(deserialize_with = "nan_num")]
    pub height: f64,
    #[serde(rename = "R", deserialize_with = "nan_num")]
    pub r: f64,
    #[serde(deserialize_with = "nan_num")]
    pub rough_over: f64,
    #[serde(deserialize_with = "nan_num")]
    pub finish_over: f64,
    #[serde(deserialize_with = "nan_num")]
    pub step_down: f64,
    #[serde(deserialize_with = "nan_num")]
    pub allowance: f64,
}

#[derive(Deserialize, Clone, Debug)]
pub struct MouldPath {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MouldJob {
    pub paths: Vec<MouldPath>,
    pub side: f64,
    pub opts: MouldOpts,
    /// der Fräser (Form der Schneide), wie profile() in view3d/carveSim.ts ihn liest
    pub tool: Option<Tool>,
    #[serde(deserialize_with = "nan_num")]
    pub feed: f64,
    #[serde(deserialize_with = "nan_num")]
    pub plunge: f64,
    #[serde(deserialize_with = "nan_num")]
    pub safe_z: f64,
}

/// Tiefste erlaubte Spitze, wenn die Fräsermitte bei u steht
fn cutter_z(u: f64, o: &MouldOpts, shape: &dyn Fn(f64) -> f64) -> f64 {
    let n = mx(60.0, mn(1200.0, (2.0 * o.r / 0.01).ceil()));
    let mut z = f64::NEG_INFINITY;
    let mut test = |r: f64| {
        let h = shape(mn(o.r, r.abs()));
        if h.is_finite() {
            z = mx(z, profile_z(&o.kind, u + r, o.width, o.height) - h);
        }
    };
    let mut k = 0.0;
    while k <= n {
        test(-o.r + 2.0 * o.r * k / n);
        k += 1.0;
    }
    // an Stufen genau auf der Kante prüfen
    for e in [0.0, o.width / 2.0, o.width] {
        for sg in [-1e-6, 1e-6] {
            let r = e + sg - u;
            if r.abs() <= o.r + 2e-6 {
                test(r);
            }
        }
    }
    mn(0.0, z)
}

#[derive(Clone, Copy, Debug)]
struct Lane {
    u: f64,
    z: f64,
    from: f64,
    finish: bool,
}

fn lanes(o: &MouldOpts, shape: &dyn Fn(f64) -> f64) -> Vec<Lane> {
    let (u0, u1) = (-o.r, o.width + o.r);
    let grid = |step: f64| -> Vec<f64> {
        let n = mx(1.0, ((u1 - u0) / mx(0.02, step)).ceil());
        let mut v = vec![];
        let mut k = 0.0;
        while k <= n {
            v.push(u0 + (u1 - u0) * k / n);
            k += 1.0;
        }
        v
    };
    let mut out: Vec<Lane> = vec![];
    let rough: Vec<(f64, f64)> = grid(o.rough_over).into_iter().map(|u| (u, cutter_z(u, o, shape))).collect();
    let down = mx(0.05, o.step_down);
    let floor = rough.iter().fold(f64::INFINITY, |a, r| mn(a, r.1));
    // schruppen: Ebene für Ebene, nur wo noch etwas zu holen ist
    let (mut lv, mut prev) = (-down, 0.0);
    loop {
        let level = mx(lv, floor + o.allowance);
        for &(u, rz) in &rough {
            let z = mx(level, rz + o.allowance);
            if z < prev - 1e-6 && z < -1e-6 {
                out.push(Lane { u, z, from: prev, finish: false });
            }
        }
        if level <= floor + o.allowance + 1e-9 {
            break;
        }
        prev = level;
        if out.len() > 20000 {
            break;
        }
        lv -= down;
    }
    for u in grid(o.finish_over) {
        let z = cutter_z(u, o, shape);
        if z < -1e-4 {
            out.push(Lane { u, z, from: 0.0, finish: true });
        }
    }
    out
}

/// Profil und Fräser, wie das Fenster sie für die Vorschau und die Tests schickt
#[derive(Deserialize, Clone, Debug)]
pub struct MouldLook {
    pub opts: MouldOpts,
    pub tool: Option<Tool>,
}

/// Die Bahnen quer (u, z, von, Schlichten) – für die Tests
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn mould_lanes(j: &MouldLook) -> Value {
    let prof = cutter_profile(j.tool.as_ref());
    let shape = |r: f64| prof.at(r);
    json!(lanes(&j.opts, &shape).iter().map(|l| json!({ "u": l.u, "z": l.z, "from": l.from, "finish": l.finish })).collect::<Vec<_>>())
}

/// Tiefste erlaubte Spitze bei u – für die Tests
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn mould_cutter_z(u: f64, j: &MouldLook) -> f64 {
    let prof = cutter_profile(j.tool.as_ref());
    cutter_z(u, &j.opts, &|r: f64| prof.at(r))
}

/// Vorschau im Dialog: an n+1 Stellen von u0 bis u1 die Oberfläche nach dem Schlichten (left) und das gewünschte Profil,
/// soweit der Fräser hinkommt (want = kleiner von beiden)
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn mould_preview(j: &MouldLook, u0: f64, u1: f64, n: usize) -> Value {
    let prof = cutter_profile(j.tool.as_ref());
    let shape = |r: f64| prof.at(r);
    let o = &j.opts;
    let fin: Vec<Lane> = lanes(o, &shape).into_iter().filter(|l| l.finish).collect();
    let left = |u: f64| {
        let mut z = 0.0;
        for l in &fin {
            let r = (u - l.u).abs();
            if r <= o.r {
                let h = shape(r);
                if h.is_finite() {
                    z = mn(z, l.z + h);
                }
            }
        }
        z
    };
    let us: Vec<f64> = (0..=n).map(|i| u0 + (u1 - u0) * i as f64 / n as f64).collect();
    let l: Vec<f64> = us.iter().map(|&u| left(u)).collect();
    let w: Vec<f64> = us.iter().zip(&l).map(|(&u, &z)| mn(z, profile_z(&o.kind, u, o.width, o.height))).collect();
    json!({ "left": l, "want": w })
}

/// Vorschau im Dialog: Schnitt durch die dickste Stelle eines Buchstabens mit Grat, an n+1 Stellen von −span bis span
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn ridge_curve(inr: f64, span: f64, depth: f64, angle: f64, tip_dia: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| {
            let x = -span + 2.0 * span * i as f64 / n as f64;
            let dd = inr - x.abs();
            if dd <= 0.0 { -depth } else { ridge_height(dd, depth, angle, tip_dia) }
        })
        .collect()
}

/// Schnitt der Geraden a–b und c–d, wenn er gleich bei ihren Enden liegt
fn cross_near(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let (dx, dy, ex, ey) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
    let den = dx * ey - dy * ex;
    if den.abs() < 1e-12 {
        return None;
    }
    let t = ((c.x - a.x) * ey - (c.y - a.y) * ex) / den;
    let q = p(a.x + dx * t, a.y + dy * t);
    if hypot2(q.x - b.x, q.y - b.y) < 0.5 {
        Some(q)
    } else {
        None
    }
}
fn thin(v: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = vec![];
    for i in 0..v.len() {
        let b = v[i];
        if let (Some(&a), Some(&c)) = (out.last(), v.get(i + 1)) {
            let l = hypot2(c.x - a.x, c.y - a.y);
            if l > 1e-9 && ((c.x - a.x) * (a.y - b.y) - (a.x - b.x) * (c.y - a.y)).abs() / l < 0.002 {
                continue;
            }
        }
        out.push(b);
    }
    out
}

/// Linie um d nach links (d > 0) versetzen; in engen Stellen fallen Stücke weg
pub fn offset_open(pts: &[Pt], d: f64) -> Vec<Vec<Pt>> {
    let pv: Vec<Pt> = (0..pts.len()).filter(|&i| i == 0 || hypot2(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y) > 1e-9).map(|i| pts[i]).collect();
    if pv.len() < 2 {
        return vec![];
    }
    if d.abs() < 1e-9 {
        return vec![pv];
    }
    let step = 0.15;
    let mut raw: Vec<Pt> = vec![];
    for i in 0..pv.len() - 1 {
        let (a, b) = (pv[i], pv[i + 1]);
        let l = hypot2(b.x - a.x, b.y - a.y);
        let nx = -(b.y - a.y) / l * d;
        let ny = (b.x - a.x) / l * d;
        if i > 0 {
            // Außenecke: Bogen um die Ecke
            let o = pv[i - 1];
            let l0 = hypot2(a.x - o.x, a.y - o.y);
            let a0 = jsmath::atan2((a.x - o.x) / l0 * d, -(a.y - o.y) / l0 * d);
            let a1 = jsmath::atan2(ny, nx);
            let mut sw = a1 - a0;
            while sw > PI {
                sw -= 2.0 * PI;
            }
            while sw < -PI {
                sw += 2.0 * PI;
            }
            let n = (sw.abs() * d.abs() / step).ceil();
            let mut k = 1.0;
            while k < n {
                raw.push(p(a.x + d.abs() * jsmath::cos(a0 + sw * k / n), a.y + d.abs() * jsmath::sin(a0 + sw * k / n)));
                k += 1.0;
            }
        }
        let n = mx(1.0, (l / step).ceil());
        let mut k = 0.0;
        while k <= n {
            raw.push(p(a.x + (b.x - a.x) * k / n + nx, a.y + (b.y - a.y) * k / n + ny));
            k += 1.0;
        }
    }
    let near = |q: Pt| -> f64 {
        let mut m = f64::INFINITY;
        for i in 0..pv.len() - 1 {
            let (a, b) = (pv[i], pv[i + 1]);
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let t = mx(0.0, mn(1.0, ((q.x - a.x) * dx + (q.y - a.y) * dy) / (dx * dx + dy * dy)));
            m = mn(m, hypot2(q.x - a.x - t * dx, q.y - a.y - t * dy));
        }
        m
    };
    let mut runs: Vec<Vec<Pt>> = vec![];
    let mut cur: Vec<Pt> = vec![];
    for &q in &raw {
        if near(q) >= d.abs() - 1e-4 {
            cur.push(q);
        } else {
            if cur.len() > 1 {
                runs.push(std::mem::take(&mut cur));
            }
            cur.clear();
        }
    }
    if cur.len() > 1 {
        runs.push(cur);
    }
    // benachbarte Stücke an der Innenecke verbinden: dort, wo sich ihre Enden kreuzen
    let mut out: Vec<Vec<Pt>> = vec![];
    for r in runs {
        if let Some(last) = out.last_mut() {
            let (e, s0) = (last[last.len() - 1], r[0]);
            if hypot2(e.x - s0.x, e.y - s0.y) < step * 3.0 {
                let (a, b) = (last[last.len() - 2], r[1]);
                if let Some(x) = cross_near(a, e, s0, b) {
                    last.push(x);
                }
                last.extend_from_slice(&r);
                continue;
            }
        }
        out.push(r);
    }
    out.iter().map(|r| thin(r)).filter(|r| r.len() > 1).collect()
}

/// Bahnen einer Kontur im Abstand u. side: +1 außen/links, −1 innen/rechts
fn lane_at(pts: &[Pt], closed: bool, side: f64, u: f64) -> Vec<(Vec<Pt>, bool)> {
    if !closed {
        return offset_open(pts, side * u).into_iter().map(|q| (q, false)).collect();
    }
    let xy: Vec<[f64; 2]> = pts.iter().map(|q| [q.x, q.y]).collect();
    offset_polygon(&xy, side * u, 0.01).into_iter().map(|l| (l.iter().map(|&[x, y]| p(x, y)).collect(), true)).collect()
}

/// G-Code-Zeilen (ohne Kopf); lost = Bahnen, die in engen Stellen wegfallen
pub fn mould_lines(j: &MouldJob) -> Value {
    let prof = cutter_profile(j.tool.as_ref());
    let shape = |r: f64| prof.at(r);
    let f = |v: f64| to_fixed(v, 3);
    let mut lines: Vec<String> = vec![];
    let (mut cut, mut air, mut lost, mut lx, mut ly) = (0.0, 0.0, 0usize, 0.0, 0.0);
    let all = lanes(&j.opts, &shape);
    let tan = jsmath::tan(3.0 * PI / 180.0);
    let mut cache: HashMap<String, Vec<(Vec<Pt>, bool)>> = HashMap::new();
    let done_out = |lines: Vec<String>, cut: f64, air: f64, lost: usize| json!({ "lines": lines, "cut": cut, "air": air, "lost": lost });
    for (pi, path) in j.paths.iter().enumerate() {
        for ln in &all {
            let key = format!("{pi}|{}", to_fixed(ln.u, 4));
            let loops = cache.entry(key).or_insert_with(|| lane_at(&path.pts, path.closed, j.side, ln.u)).clone();
            if loops.is_empty() {
                lost += 1;
            }
            for (pts, closed) in &loops {
                let s = pts[0];
                let mut seq = pts.clone();
                if *closed {
                    seq.push(s);
                }
                lines.push(format!("G0 X{} Y{}", f(s.x), f(s.y)));
                air += hypot2(s.x - lx, s.y - ly);
                let top = mn(0.0, if ln.finish { mn(0.0, ln.z + j.opts.allowance) } else { ln.from });
                let drop = top - ln.z;
                let mut done = 0.0;
                let total = (1..seq.len()).fold(0.0, |a, i| a + hypot2(seq[i].x - seq[i - 1].x, seq[i].y - seq[i - 1].y));
                let ramp = drop / tan;
                lines.push(format!("G1 Z{} F{}", f(top), js_num(j.plunge)));
                if *closed && drop > 0.05 && total > 1.0 {
                    // geschlossen: schräg entlang der Bahn eintauchen (höchstens eine Runde), danach eine volle Runde
                    let l = mn(ramp, total);
                    for i in 1..seq.len() {
                        let (a, b) = (seq[i - 1], seq[i]);
                        let d = hypot2(b.x - a.x, b.y - a.y);
                        let feed = if i == 1 { format!(" F{}", js_num(j.feed)) } else { String::new() };
                        if done < l - 1e-9 && done + d > l + 1e-9 {
                            let t = (l - done) / d;
                            lines.push(format!("G1 X{} Y{} Z{}{feed}", f(a.x + (b.x - a.x) * t), f(a.y + (b.y - a.y) * t), f(ln.z)));
                            lines.push(format!("G1 X{} Y{}", f(b.x), f(b.y)));
                        } else if done < l - 1e-9 {
                            lines.push(format!("G1 X{} Y{} Z{}{feed}", f(b.x), f(b.y), f(top - drop * mn(1.0, (done + d) / l))));
                        } else {
                            lines.push(format!("G1 X{} Y{}", f(b.x), f(b.y)));
                        }
                        done += d;
                    }
                    cut += total;
                } else {
                    lines.push(format!("G1 Z{} F{}", f(ln.z), js_num(j.plunge)));
                }
                for (i, q) in seq[1..].iter().enumerate() {
                    lines.push(format!("G1 X{} Y{}{}", f(q.x), f(q.y), if i == 0 { format!(" F{}", js_num(j.feed)) } else { String::new() }));
                }
                cut += total;
                let e = seq[seq.len() - 1];
                lx = e.x;
                ly = e.y;
                lines.push(format!("G0 Z{}", f(j.safe_z)));
            }
            if lines.len() > 600_000 {
                return done_out(lines, cut, air, lost);
            }
        }
    }
    done_out(lines, cut, air, lost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn same_deco_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("deco-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let tex = all["textures"].as_array().unwrap();
        assert!(tex.len() >= 25);
        for c in tex {
            let loops: Vec<Vec<Pt>> = serde_json::from_value(c["loops"].clone()).unwrap();
            let o: TextureOpts = serde_json::from_value(c["o"].clone()).unwrap();
            let got = make_texture(&loops, &o).map(|t| json!(t)).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        let ridges = all["ridges"].as_array().unwrap();
        for c in ridges {
            let loops: Vec<Vec<Pt>> = serde_json::from_value(c["loops"].clone()).unwrap();
            let o: RidgeOpts = serde_json::from_value(c["o"].clone()).unwrap();
            assert_eq!(exact_diff(&ridge_plan(&loops, &o), &c["want"], ""), None, "{}", c["name"]);
            let depth = c["want"]["plan"]["depth"].as_f64().unwrap_or(f64::NAN);
            let heights: Vec<f64> = (0..=10).map(|k| ridge_height(k as f64 * 0.7, depth, o.angle, o.tip_dia)).collect();
            assert_eq!(exact_diff(&json!(heights), &c["heights"], ""), None, "heights {}", c["name"]);
        }
        let moulds = all["moulds"].as_array().unwrap();
        assert!(moulds.len() >= 15);
        for c in moulds {
            let job: MouldJob = serde_json::from_value(c["job"].clone()).unwrap();
            assert_eq!(exact_diff(&mould_lines(&job), &c["want"], ""), None, "{}", c["name"]);
        }
        for c in all["profiles"].as_array().unwrap() {
            let got: Vec<f64> = (0..=40).map(|k| profile_z(c["kind"].as_str().unwrap(), -2.0 + k as f64 * 0.5, 15.0, 8.0)).collect();
            assert_eq!(exact_diff(&json!(got), &c["want"], ""), None, "profile {}", c["kind"]);
        }
        println!("{} textures, {} ridges and {} mouldings the same as deco/*.ts", tex.len(), ridges.len(), moulds.len());
    }
}
