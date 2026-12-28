//! FALTSCHACHTEL AUS EINEM STÜCK – Zwilling von `src/foldBox.ts`: Steckschachtel (tuck) und Schale mit Klappdeckel
//! (tray) aus dünnem Karton, Wände, Klappen mit abgeschrägten Ecken, Laschen mit Widerhaken und Schlitzen, Fenster,
//! Aufhängeloch, Faltlinien (gekürzt) und Perforation, Fehler und Warnungen. Der Umriss wird mit polyclip.rs vereint.
//! Nur Vergleich beim Einfügen (foldBoxGen.ts); eingefügt wird weiter, was das Fenster gerechnet hat.
//! Fälle: `tests/fixtures/foldbox-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_num, js_round};
use crate::polyclip::{self, Multi, Op};
use serde::{Deserialize, Deserializer, Serialize};

/// Leeres Feld im Fenster (NaN) kommt als null an: als NaN lesen, damit dieselbe Fehlermeldung kommt wie früher im Fenster
fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}
use serde_json::{json, Map, Value};
use std::f64::consts::PI;

type XY = [f64; 2];

const FOLD_END_GAP: f64 = 0.5;
pub(crate) const MAX_THICKNESS: f64 = 3.0;
pub(crate) const THIN_LIMIT: f64 = 1.5;
const PERF_CUT: f64 = 4.0;
const PERF_BRIDGE: f64 = 2.0;
pub(crate) const MIN_SIZE: f64 = 15.0;
pub(crate) const MIN_FLAP: f64 = 3.0;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct FoldBoxOptions {
    pub style: String,
    #[serde(deserialize_with = "nan_num")]
    pub width: f64,
    #[serde(deserialize_with = "nan_num")]
    pub depth: f64,
    #[serde(deserialize_with = "nan_num")]
    pub height: f64,
    pub outside: bool,
    #[serde(deserialize_with = "nan_num")]
    pub thickness: f64,
    #[serde(deserialize_with = "nan_num")]
    pub flap: f64,
    #[serde(deserialize_with = "nan_num")]
    pub clearance: f64,
    pub lock: bool,
    #[serde(deserialize_with = "nan_num")]
    pub window_w: f64,
    #[serde(deserialize_with = "nan_num")]
    pub window_h: f64,
    #[serde(deserialize_with = "nan_num")]
    pub hang_d: f64,
    pub fold_out: String,
}

pub(crate) fn snap(v: f64) -> f64 {
    js_round(v * 1000.0) / 1000.0
}
fn clamp(v: f64, a: f64, b: f64) -> f64 {
    mn(b, mx(a, v))
}
pub(crate) fn fmt(v: f64) -> String {
    js_num(jsmath::to_fixed(v, 1).parse().unwrap_or(f64::NAN))
}

pub(crate) fn msg(key: &str, vars: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    m.insert("key".into(), json!(key));
    if !vars.is_empty() {
        let mut v = Map::new();
        for (k, x) in vars {
            v.insert(k.into(), x);
        }
        m.insert("vars".into(), Value::Object(v));
    }
    Value::Object(m)
}

pub fn inner_sizes(o: &FoldBoxOptions) -> (f64, f64, f64) {
    let t = o.thickness;
    if !o.outside {
        return (o.width, o.depth, o.height);
    }
    if o.style == "tuck" {
        (o.width - 2.0 * t, o.depth - 2.0 * t, o.height - 4.0 * t)
    } else {
        (o.width - 6.0 * t, o.depth - 2.0 * t, o.height - 2.0 * t)
    }
}

pub(crate) fn flap_poly(a: XY, b: XY, n: XY, len: f64) -> Vec<XY> {
    let l = hypot2(b[0] - a[0], b[1] - a[1]);
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let ch = mn(mn(len / 2.0, l / 4.0), 6.0);
    let at = |p: XY, s: f64, d: f64| -> XY { [p[0] + u[0] * s + n[0] * d, p[1] + u[1] * s + n[1] * d] };
    vec![a, b, at(b, 0.0, len - ch), at(b, -ch, len), at(a, ch, len), at(a, 0.0, len - ch)]
}

pub(crate) fn tab_width(span: f64) -> f64 {
    clamp(span * 0.25, 6.0, 20.0)
}
fn barb_of(c: f64) -> f64 {
    mx(0.8, c + 0.5)
}
fn neck_of(t: f64, c: f64) -> f64 {
    t + c + 0.3
}
fn head_of(tw: f64) -> f64 {
    mn(4.0, tw / 2.0)
}

pub(crate) fn tab_poly(at: XY, n: XY, tw: f64, t: f64, c: f64) -> Vec<XY> {
    let u = [-n[1], n[0]];
    let (neck, head, barb) = (neck_of(t, c), head_of(tw), barb_of(c));
    let p = |s: f64, d: f64| -> XY { [at[0] + u[0] * s + n[0] * d, at[1] + u[1] * s + n[1] * d] };
    vec![
        p(-tw / 2.0, 0.0),
        p(-tw / 2.0, neck),
        p(-tw / 2.0 - barb, neck),
        p(-tw / 2.0 + 1.0, neck + head),
        p(tw / 2.0 - 1.0, neck + head),
        p(tw / 2.0 + barb, neck),
        p(tw / 2.0, neck),
        p(tw / 2.0, 0.0),
    ]
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<XY> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

pub(crate) fn round_hole(cx: f64, cy: f64, d: f64) -> Vec<XY> {
    (0..32)
        .map(|i| {
            let a = i as f64 * PI / 16.0;
            [cx + jsmath::cos(a) * d / 2.0, cy + jsmath::sin(a) * d / 2.0]
        })
        .collect()
}

pub(crate) fn window_hole(cx: f64, cy: f64, w: f64, h: f64) -> Vec<XY> {
    let (x0, x1, y0, y1) = (cx - w / 2.0, cx + w / 2.0, cy - h / 2.0, cy + h / 2.0);
    let r = mn(mn(1.0, w / 4.0), h / 4.0);
    vec![[x0 + r, y0], [x1 - r, y0], [x1, y0 + r], [x1, y1 - r], [x1 - r, y1], [x0 + r, y1], [x0, y1 - r], [x0, y0 + r]]
}

pub(crate) fn clean_ring(ring: &[XY]) -> Vec<XY> {
    let mut r = ring.to_vec();
    if r.len() > 1 && r[0][0] == r[r.len() - 1][0] && r[0][1] == r[r.len() - 1][1] {
        r.pop();
    }
    let n = r.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b, c) = (r[(i + n - 1) % n], r[i], r[(i + 1) % n]);
        if ((b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])).abs() > 1e-6 {
            out.push(b);
        }
    }
    out
}

pub(crate) fn fold(list: &mut Vec<[XY; 2]>, a: XY, b: XY) {
    let l = hypot2(b[0] - a[0], b[1] - a[1]);
    if l <= 2.0 * FOLD_END_GAP + 1.0 {
        return;
    }
    let (ux, uy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
    list.push([[a[0] + ux * FOLD_END_GAP, a[1] + uy * FOLD_END_GAP], [b[0] - ux * FOLD_END_GAP, b[1] - uy * FOLD_END_GAP]]);
}

pub(crate) fn perforate(line: [XY; 2]) -> Vec<[XY; 2]> {
    let (cut, bridge) = (PERF_CUT, PERF_BRIDGE);
    let [a, b] = line;
    let l = hypot2(b[0] - a[0], b[1] - a[1]);
    let at = |s: f64| -> XY { [a[0] + (b[0] - a[0]) * s / l, a[1] + (b[1] - a[1]) * s / l] };
    let n = ((l - bridge) / (cut + bridge)).floor();
    if n < 1.0 {
        return if l > 2.0 * bridge + 1.0 { vec![[at(bridge), at(l - bridge)]] } else { Vec::new() };
    }
    let start = (l - (n * cut + (n - 1.0) * bridge)) / 2.0;
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < n {
        let s = start + i * (cut + bridge);
        out.push([at(s), at(s + cut)]);
        i += 1.0;
    }
    out
}

struct Lock {
    kind: &'static str,
    at: XY,
    neck: f64,
    tab_w: f64,
    head_w: f64,
    slot: [f64; 4], // x0, y0, x1, y1
}

#[derive(Default)]
struct Build {
    polys: Vec<Vec<XY>>,
    holes: Vec<Vec<XY>>,
    folds: Vec<[XY; 2]>,
    panels: Vec<(&'static str, f64, f64, f64, f64)>,
    flaps: Vec<(String, [XY; 2], f64)>,
    locks: Vec<Lock>,
    tuck: f64,
    side: f64,
    outer: (f64, f64, f64),
}

impl Build {
    fn panel(&mut self, name: &'static str, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.panels.push((name, x0, y0, x1 - x0, y1 - y0));
        self.polys.push(rect(x0, y0, x1, y1));
    }
    fn add_flap(&mut self, name: &str, a: XY, e: XY, n: XY, len: f64) {
        self.polys.push(flap_poly(a, e, n, len));
        self.flaps.push((name.to_string(), [a, e], len));
        fold(&mut self.folds, a, e);
    }
    #[allow(clippy::too_many_arguments)]
    fn add_lock(&mut self, kind: &'static str, at: XY, n: XY, tw: f64, t: f64, c: f64, sc: XY, along_x: bool) {
        let (long, thin) = (tw + 2.0 * c, t + c);
        let (w, h) = if along_x { (long, thin) } else { (thin, long) };
        let slot = [sc[0] - w / 2.0, sc[1] - h / 2.0, sc[0] + w / 2.0, sc[1] + h / 2.0];
        self.polys.push(tab_poly(at, n, tw, t, c));
        self.holes.push(rect(slot[0], slot[1], slot[2], slot[3]));
        self.locks.push(Lock { kind, at, neck: neck_of(t, c), tab_w: tw, head_w: tw + 2.0 * barb_of(c), slot });
    }
}

fn check_flap(wanted: f64, max: f64, key: &str, warnings: &mut Vec<Value>) -> f64 {
    if wanted <= max {
        return wanted;
    }
    warnings.push(msg(key, vec![("want", json!(fmt(wanted))), ("max", json!(fmt(mx(0.0, max))))]));
    mx(MIN_FLAP, max)
}

fn window_err(errors: &mut Vec<Value>, o: &FoldBoxOptions, max_w: f64, max_h: f64) {
    if o.window_w > max_w || o.window_h > max_h {
        errors.push(msg("fold.err.window", vec![("w", json!(fmt(mx(0.0, max_w)))), ("h", json!(fmt(mx(0.0, max_h))))]));
    }
}

fn hang_err(errors: &mut Vec<Value>, o: &FoldBoxOptions, max_d: f64) {
    if o.hang_d > max_d {
        errors.push(msg("fold.err.hang", vec![("max", json!(fmt(mx(0.0, max_d))))]));
    }
}

fn build_tuck(o: &FoldBoxOptions, w: f64, d: f64, h: f64, errors: &mut Vec<Value>, warnings: &mut Vec<Value>) -> Build {
    let (t, c) = (o.thickness, o.clearance);
    let (wf, df) = (w + t, d + t);
    let hm = h + 3.0 * t;
    let front_w = wf + t / 2.0;
    let x1 = front_w;
    let x2 = x1 + df;
    let x3 = x2 + wf;
    let x4 = x3 + df;
    let lid_l = d - c;
    let m = t + c;
    let tuck_w = wf - 2.0 * m;
    let thin = t + c;
    let tuck = check_flap(o.flap, h / 2.0 - c - if o.lock { thin } else { 0.0 }, "fold.warn.tuckLong", warnings);
    let side = check_flap(o.flap, wf / 2.0 - c, "fold.warn.dustLong", warnings);
    let lock_w = tab_width(tuck_w);
    let seam_max = (if o.lock { wf / 2.0 - lock_w / 2.0 - c - 2.0 } else { w - 3.0 }) - thin - t / 2.0;
    if seam_max < MIN_FLAP {
        errors.push(msg("fold.err.narrow", vec![]));
    }
    let seam = mx(MIN_FLAP, mn(o.flap, seam_max));
    let mut b = Build { tuck, side, outer: (w + 2.0 * t, d + 2.0 * t, h + 4.0 * t), ..Default::default() };
    b.panel("front", 0.0, 0.0, x1, hm);
    b.panel("sideL", x1, t, x2, hm - t);
    b.panel("back", x2, 0.0, x3, hm);
    b.panel("sideR", x3, t, x4, hm - t);
    b.panel("lid", x2, hm, x3, hm + lid_l);
    b.panel("floor", x2, -lid_l, x3, 0.0);
    fold(&mut b.folds, [x1, t], [x1, hm - t]);
    fold(&mut b.folds, [x2, t], [x2, hm - t]);
    fold(&mut b.folds, [x3, t], [x3, hm - t]);
    fold(&mut b.folds, [x2, hm], [x3, hm]);
    fold(&mut b.folds, [x2, 0.0], [x3, 0.0]);
    b.add_flap("tuckTop", [x2 + m, hm + lid_l], [x3 - m, hm + lid_l], [0.0, 1.0], tuck);
    b.add_flap("tuckBottom", [x2 + m, -lid_l], [x3 - m, -lid_l], [0.0, -1.0], tuck);
    for (nm, xa, xb) in [("dustL", x1, x2), ("dustR", x3, x4)] {
        b.add_flap(&format!("{nm}Top"), [xa + m, hm - t], [xb - m, hm - t], [0.0, 1.0], side);
        b.add_flap(&format!("{nm}Bottom"), [xa + m, t], [xb - m, t], [0.0, -1.0], side);
    }
    let (sy0, sy1) = (t + c, hm - t - c);
    b.add_flap("seam", [x4, sy0], [x4, sy1], [1.0, 0.0], seam);
    let seam_tab_w = tab_width((sy1 - sy0) / 2.0);
    let seam_ys = if sy1 - sy0 >= 40.0 { vec![sy0 + (sy1 - sy0) / 4.0, sy0 + 3.0 * (sy1 - sy0) / 4.0] } else { vec![(sy0 + sy1) / 2.0] };
    let seam_edge = t / 2.0 + seam;
    for y in seam_ys {
        b.add_lock("seam", [x4 + seam, y], [1.0, 0.0], seam_tab_w, t, c, [seam_edge + thin / 2.0, y], false);
    }
    let cx = x1 - wf / 2.0;
    let back_cx = (x2 + x3) / 2.0;
    if o.lock {
        b.add_lock("tuck", [back_cx, hm + lid_l + tuck], [0.0, 1.0], lock_w, t, c, [cx, hm - tuck - thin / 2.0], true);
        b.add_lock("tuck", [back_cx, -lid_l - tuck], [0.0, -1.0], lock_w, t, c, [cx, tuck + thin / 2.0], true);
    }
    if o.window_w > 0.0 && o.window_h > 0.0 {
        let reserve = tuck + if o.lock { thin } else { 0.0 } + 2.0;
        window_err(errors, o, 2.0 * mn(cx - (seam_edge + thin + 2.0), x1 - 2.0 - cx), hm - 2.0 * reserve);
        b.holes.push(window_hole(cx, hm / 2.0, o.window_w, o.window_h));
    }
    if o.hang_d > 0.0 {
        hang_err(errors, o, mn(wf - 6.0, hm - 8.0));
        b.holes.push(round_hole(back_cx, hm - 4.0 - o.hang_d / 2.0, o.hang_d));
    }
    b
}

fn build_tray(o: &FoldBoxOptions, w: f64, d: f64, h: f64, errors: &mut Vec<Value>, warnings: &mut Vec<Value>) -> Build {
    let (t, c) = (o.thickness, o.clearance);
    let (fw, fd) = (w + 5.0 * t, d + t);
    let (back_h, front_h, side_h) = (h + t, h + t / 2.0, h);
    let lid_l = d - c;
    let m = 2.5 * t + c;
    let thin = t + c;
    let ret_l = h - t / 2.0 - c;
    let ret_m = t / 2.0 + c;
    let tuck_w = fw - 2.0 * m;
    let tuck = check_flap(o.flap, h - c - 2.0, "fold.warn.tuckLong", warnings);
    let side = check_flap(o.flap, fd / 2.0 - c, "fold.warn.dustLong", warnings);
    let mut b = Build { tuck, side, outer: (w + 6.0 * t, d + 2.0 * t, h + 2.0 * t), ..Default::default() };
    let lid_y = fd + back_h;
    b.panel("floor", 0.0, 0.0, fw, fd);
    b.panel("front", 0.0, -front_h, fw, 0.0);
    b.panel("back", 0.0, fd, fw, lid_y);
    b.panel("lid", 0.0, lid_y, fw, lid_y + lid_l);
    b.panel("sideL", -side_h, 0.0, 0.0, fd);
    b.panel("sideR", fw, 0.0, fw + side_h, fd);
    fold(&mut b.folds, [0.0, 0.0], [fw, 0.0]);
    fold(&mut b.folds, [0.0, fd], [fw, fd]);
    fold(&mut b.folds, [0.0, lid_y], [fw, lid_y]);
    fold(&mut b.folds, [0.0, 0.0], [0.0, fd]);
    fold(&mut b.folds, [fw, 0.0], [fw, fd]);
    b.add_flap("tuckTop", [m, lid_y + lid_l], [fw - m, lid_y + lid_l], [0.0, 1.0], tuck);
    let (z0, z1) = (t + c, h - c);
    for (nm, x, nx) in [("earL", 0.0, -1.0), ("earR", fw, 1.0)] {
        b.add_flap(&format!("{nm}Front"), [x, -z1], [x, -z0], [nx, 0.0], side);
        b.add_flap(&format!("{nm}Back"), [x, fd + z0], [x, fd + z1], [nx, 0.0], side);
    }
    let ret_span = fd - 2.0 * ret_m;
    let ret_tab = tab_width(ret_span / 2.0);
    let ret_ys = if ret_span >= 40.0 { vec![ret_m + ret_span / 4.0, ret_m + 3.0 * ret_span / 4.0] } else { vec![fd / 2.0] };
    for (nm, hx, nx, slot_x) in [("returnL", -side_h, -1.0, 2.0 * t), ("returnR", fw + side_h, 1.0, fw - 2.0 * t)] {
        b.add_flap(nm, [hx, ret_m], [hx, fd - ret_m], [nx, 0.0], ret_l);
        for &y in &ret_ys {
            b.add_lock("return", [hx + nx * ret_l, y], [nx, 0.0], ret_tab, t, c, [slot_x, y], false);
        }
    }
    let cx = fw / 2.0;
    if o.lock {
        let lock_w = tab_width(tuck_w);
        b.add_lock("tuck", [cx, lid_y + lid_l + tuck], [0.0, 1.0], lock_w, t, c, [cx, -(back_h - tuck - thin / 2.0)], true);
    }
    if o.window_w > 0.0 && o.window_h > 0.0 {
        window_err(errors, o, fw - 6.0, lid_l - 6.0);
        b.holes.push(window_hole(cx, lid_y + lid_l / 2.0, o.window_w, o.window_h));
    }
    if o.hang_d > 0.0 {
        hang_err(errors, o, mn(fw - 6.0, back_h - 8.0));
        b.holes.push(round_hole(cx, lid_y - 4.0 - o.hang_d / 2.0, o.hang_d));
    }
    b
}

fn empty(inner: (f64, f64, f64), errors: Vec<Value>, warnings: Vec<Value>) -> Value {
    json!({ "outline": [], "holes": [], "folds": [], "dashes": [], "panels": [], "flaps": [], "locks": [], "w": 0, "h": 0,
        "inner": { "w": inner.0, "d": inner.1, "h": inner.2 }, "outer": { "w": 0, "d": 0, "h": 0 }, "lengths": { "tuck": 0, "side": 0 },
        "errors": errors, "warnings": warnings })
}

pub fn fold_box(o: &FoldBoxOptions) -> Result<Value, String> {
    if crate::foldmore::STYLES.contains(&o.style.as_str()) {
        return crate::foldmore::fold_more(o);
    }
    let mut errors: Vec<Value> = Vec::new();
    let mut warnings: Vec<Value> = Vec::new();
    let t = o.thickness;
    let inner = inner_sizes(o);
    if !(t > 0.0) {
        errors.push(msg("fold.err.thickness", vec![]));
    } else if t > MAX_THICKNESS {
        errors.push(msg("fold.err.tooThick", vec![("max", json!(MAX_THICKNESS))]));
    } else if t > THIN_LIMIT {
        warnings.push(msg("fold.warn.thick", vec![("t", json!(fmt(t)))]));
    }
    let smallest = mn(mn(inner.0, inner.1), inner.2);
    if !(smallest >= MIN_SIZE) {
        errors.push(msg("fold.err.small", vec![("min", json!(MIN_SIZE))]));
    } else if t > 0.0 && t <= MAX_THICKNESS && smallest < 10.0 * t {
        errors.push(msg("fold.err.thickForSize", vec![("min", json!(fmt(10.0 * t)))]));
    }
    if !(o.flap >= MIN_FLAP) {
        errors.push(msg("fold.err.flapShort", vec![("min", json!(MIN_FLAP))]));
    }
    if !errors.is_empty() {
        return Ok(empty(inner, errors, warnings));
    }
    if o.flap < 8.0 {
        warnings.push(msg("fold.warn.flapShort", vec![]));
    }
    if (o.window_w > 0.0) != (o.window_h > 0.0) {
        warnings.push(msg("fold.warn.windowHalf", vec![]));
    }
    let b = if o.style == "tray" { build_tray(o, inner.0, inner.1, inner.2, &mut errors, &mut warnings) } else { build_tuck(o, inner.0, inner.1, inner.2, &mut errors, &mut warnings) };
    if !errors.is_empty() {
        return Ok(empty(inner, errors, warnings));
    }
    let polys: Vec<Multi> = b
        .polys
        .iter()
        .map(|p| {
            let mut r: Vec<XY> = p.iter().map(|&[x, y]| [snap(x), snap(y)]).collect();
            r.push([snap(p[0][0]), snap(p[0][1])]);
            vec![vec![r]]
        })
        .collect();
    let u = polyclip::run(Op::Union, &polys)?;
    if u.len() != 1 || u[0].len() != 1 {
        return Ok(empty(inner, vec![msg("fold.err.geometry", vec![])], warnings));
    }
    let outline = clean_ring(&u[0][0]);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for &[x, y] in &outline {
        min_x = mn(min_x, x);
        min_y = mn(min_y, y);
        max_x = mx(max_x, x);
        max_y = mx(max_y, y);
    }
    let mv = |[x, y]: XY| -> XY { [x - min_x, y - min_y] };
    let outline: Vec<XY> = outline.iter().map(|&p| mv(p)).collect();
    let folds: Vec<[XY; 2]> = b.folds.iter().map(|&[p, q]| [mv(p), mv(q)]).collect();
    let dashes: Vec<[XY; 2]> = folds.iter().flat_map(|&l| perforate(l)).collect();
    let holes: Vec<Vec<XY>> = b.holes.iter().map(|h| h.iter().map(|&p| mv(p)).collect()).collect();
    let panels: Vec<Value> = b.panels.iter().map(|&(n, x, y, w, h)| json!({ "name": n, "x": x - min_x, "y": y - min_y, "w": w, "h": h })).collect();
    let flaps: Vec<Value> = b.flaps.iter().map(|(n, hg, len)| json!({ "name": n, "hinge": [mv(hg[0]), mv(hg[1])], "len": len })).collect();
    let locks: Vec<Value> = b
        .locks
        .iter()
        .map(|l| {
            json!({ "kind": l.kind, "at": mv(l.at), "neck": l.neck, "tabW": l.tab_w, "headW": l.head_w,
                "slot": { "x0": l.slot[0] - min_x, "x1": l.slot[2] - min_x, "y0": l.slot[1] - min_y, "y1": l.slot[3] - min_y } })
        })
        .collect();
    Ok(json!({
        "outline": outline, "holes": holes, "folds": folds, "dashes": dashes, "panels": panels, "flaps": flaps, "locks": locks,
        "w": max_x - min_x, "h": max_y - min_y,
        "inner": { "w": inner.0, "d": inner.1, "h": inner.2 }, "outer": { "w": b.outer.0, "d": b.outer.1, "h": b.outer.2 },
        "lengths": { "tuck": b.tuck, "side": b.side }, "errors": errors, "warnings": warnings
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn same_fold_boxes_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("foldbox-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 25);
        for c in &cases {
            let o: FoldBoxOptions = serde_json::from_value(c["o"].clone()).unwrap();
            let got = fold_box(&o).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        println!("{} fold boxes the same as foldBox.ts", cases.len());
    }
}
