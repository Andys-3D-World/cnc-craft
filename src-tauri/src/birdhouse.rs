//! VOGELHAUS – Zwilling von `src/birdhouse.ts` (birdhousePanels, birdhouseSize, birdProblem, holeFloor).
//!
//! Nistkasten aus flachen Platten: Giebel vorne/hinten mit Einflugloch, Seitenwände, Boden, Satteldach aus zwei Teilen,
//! Fingerzinken nach den Regeln des Box-Generators (Profile, Umriss und Zinken aus boxgen.rs), Steckdach, verzierte
//! Traufe, Reinigungsklappe auf Stiften. Anhänger: kleines Vogelhaus mit Grundplatte in vielen Formen, Firstplatte mit
//! Aufhänger, Einflugloch in vielen Formen, Zierrahmen. Schnittspalt über polyoffset.rs, Flächen über polyclip.rs.
//! Folgt dem TypeScript Zeile für Zeile. Nur Vergleich: was eingefügt wird, bestimmt weiter das Fenster
//! (editor/birdhouseGen.ts). Gemeinsame Fälle: `tests/fixtures/birdhouse-cases.json.gz`.

use crate::boxgen::{across, along, circle, flat, merge, outline, profile, Panel, Place, Pt2, Seg, V3};
use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::{self, js_round};
use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::offset_polygon;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::f64::consts::{PI, SQRT_2};

const PERCH_D: f64 = 8.0;
const CLEAR: f64 = 0.5;
const HANG_D: f64 = 5.0;
const ORN_PERCH_D: f64 = 3.0;
const HANGERS: [&str; 9] = ["ring", "arch", "point", "heart", "star", "crown", "wings", "tree", "none"];
const ENTRANCES: [&str; 13] = ["circle", "arch", "heart", "square", "triangle", "pentagon", "star", "diamond", "flower", "leaf", "tree", "clover", "none"];
const BASES: [&str; 10] = ["rect", "round", "oval", "wave", "circle", "flower", "rosette", "notched", "concave", "none"];
const ROOF_EDGES: [&str; 7] = ["plain", "scallops", "points", "teeth", "waves", "petals", "holes"];

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BirdhouseOptions {
    #[serde(deserialize_with = "nan_num")]
    pub w: f64,
    #[serde(deserialize_with = "nan_num")]
    pub d: f64,
    #[serde(deserialize_with = "nan_num")]
    pub h: f64,
    #[serde(deserialize_with = "nan_num")]
    pub t: f64,
    #[serde(deserialize_with = "nan_num")]
    pub finger: f64,
    #[serde(deserialize_with = "nan_num")]
    pub kerf: f64,
    #[serde(deserialize_with = "nan_num")]
    pub pitch: f64,
    #[serde(deserialize_with = "nan_num")]
    pub overhang: f64,
    #[serde(deserialize_with = "nan_num")]
    pub hole: f64,
    pub perch: bool,
    pub drain: bool,
    pub vent: bool,
    pub hang: bool,
    pub door: bool,
    #[serde(default)]
    pub roof_tabs: Option<bool>,
    #[serde(default)]
    pub roof_edge: Option<String>,
    #[serde(default)]
    pub edge_count: Option<f64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub hanger: Option<String>,
    #[serde(default)]
    pub entrance: Option<String>,
    #[serde(default)]
    pub frame: Option<bool>,
    #[serde(default)]
    pub base: Option<String>,
    #[serde(default)]
    pub base_margin: Option<f64>,
}

type Pt = Pt2;
fn p(x: f64, y: f64) -> Pt {
    Pt2 { x, y }
}
fn cos(x: f64) -> f64 {
    jsmath::cos(x)
}
fn sin(x: f64) -> f64 {
    jsmath::sin(x)
}
fn tan(x: f64) -> f64 {
    jsmath::tan(x)
}
fn is_orn(o: &BirdhouseOptions) -> bool {
    o.kind.as_deref() == Some("ornament")
}
fn panel(name: &str, w: f64, h: f64, pts: Vec<Pt>, holes: Option<Vec<Vec<Pt>>>, at: Option<Place>) -> Panel {
    Panel { name: name.into(), w, h, pts, holes, lines: None, at, wrap: None }
}
fn min_of(v: &[Pt], f: fn(&Pt) -> f64) -> f64 {
    v.iter().fold(f64::INFINITY, |m, q| mn(m, f(q)))
}
fn max_of(v: &[Pt], f: fn(&Pt) -> f64) -> f64 {
    v.iter().fold(f64::NEG_INFINITY, |m, q| mx(m, f(q)))
}

struct Dims {
    t: f64,
    a: f64,
    s: f64,
    w: f64,
    d: f64,
    hs: f64,
    zr: f64,
    ov: f64,
    pin_d: f64,
}

/// Abgeleitete Maße: Außenbreite W, Außentiefe D, Traufhöhe Hs, Firsthöhe Zr, Versatz der Klappe s
fn bird_dims(o: &BirdhouseOptions, door: bool) -> Dims {
    let t = mx(0.5, o.t);
    let a = (mx(15.0, mn(65.0, o.pitch)) * PI) / 180.0;
    let s = if door && !is_orn(o) { mx(4.0, t) } else { 0.0 };
    let (w, d, hs) = (o.w + 2.0 * t, o.d + 2.0 * t + s, o.h + t);
    let zr = hs + (w / 2.0) * tan(a);
    let ov = mx(0.0, o.overhang);
    let pin_d = mx(1.5, mn(4.0, t * 0.6));
    Dims { t, a, s, w, d, hs, zr, ov, pin_d }
}

struct Spot {
    r: f64,
    zc: f64,
    zp: f64,
    floor: f64,
}

/// Lage des Einfluglochs (Mitte über dem Boden außen, Radius) und der Sitzstange
fn hole_spot(o: &BirdhouseOptions) -> Spot {
    let dm = bird_dims(o, o.door);
    let r = mx(5.0, o.hole / 2.0);
    let zc = dm.hs - r - mx(10.0, dm.t + 4.0);
    let zp = zc - r - 12.0;
    Spot { r, zc, zp, floor: zc - r - dm.t }
}

pub fn bird_problem(o: &BirdhouseOptions) -> &'static str {
    if is_orn(o) {
        return orn_problem(o);
    }
    let dm = bird_dims(o, o.door);
    let t = dm.t;
    if !(o.t > 0.0) || o.w < 3.0 * t + 10.0 || o.d < 3.0 * t + 10.0 || o.h < 4.0 * t + 20.0 {
        return "small";
    }
    let sp = hole_spot(o);
    if 2.0 * sp.r > dm.w - 4.0 * t - 2.0 * CLEAR - 6.0 {
        return "holeWide";
    }
    if sp.zc - sp.r < t + 15.0 || sp.zc + sp.r > dm.hs - 4.0 {
        return "holeLow";
    }
    ""
}

fn rect_seg(l: f64, out: bool) -> Vec<Seg> {
    vec![Seg { a: 0.0, b: l, out }]
}
fn shift(segs: &[Seg], d: f64) -> Vec<Seg> {
    segs.iter().map(|g| Seg { a: g.a + d, b: g.b + d, out: g.out }).collect()
}
/// den vorderen Eck-Würfel [0, t] einer Kante einem anderen Besitzer geben
fn own_first(segs: &[Seg], t: f64, out: bool) -> Vec<Seg> {
    let mut all = vec![Seg { a: 0.0, b: t, out }];
    all.extend(segs.iter().map(|g| Seg { a: mx(g.a, t), ..*g }).filter(|g| g.b - g.a > 1e-9));
    merge(&all)
}

/// Giebel einsetzen: zwischen (W, y0) und (0, y0) kommen die Punkte `mid` (von rechts nach links)
fn insert_top(pts: &[Pt], w: f64, y0: f64, mid: &[Pt]) -> Vec<Pt> {
    let n = pts.len();
    let i = (0..n).find(|&k| {
        let (q, nx) = (pts[k], pts[(k + 1) % n]);
        (q.x - w).abs() < 1e-9 && (q.y - y0).abs() < 1e-9 && nx.x.abs() < 1e-9 && (nx.y - y0).abs() < 1e-9
    });
    match i {
        None => pts.to_vec(),
        Some(i) => {
            let mut out = pts[..=i].to_vec();
            out.extend_from_slice(mid);
            out.extend_from_slice(&pts[i + 1..]);
            out
        }
    }
}

// ---------- Dach ----------

fn slope_tabs(o: &BirdhouseOptions, s_end: f64) -> Vec<[f64; 2]> {
    let dm = bird_dims(o, o.door);
    let t = dm.t;
    if o.roof_tabs != Some(true) || dm.ov < mx(2.0, 0.7 * t) {
        return vec![];
    }
    let s0 = mx(1.5, 0.5 * t);
    let s1 = s_end - mx(1.5, 0.5 * t);
    let l = s1 - s0;
    if l < 3.0 * t {
        return vec![];
    }
    let k = mn(7.0, mx(3.0, 2.0 * (l / mx(t, o.finger) / 2.0).floor() + 1.0));
    let g = l / k;
    let mut out = vec![];
    let mut i = 1.0;
    while i < k {
        out.push([s0 + i * g, s0 + (i + 1.0) * g]);
        i += 2.0;
    }
    out
}

fn gable_top(w: f64, y0: f64, a: f64, t: f64, top: &[Pt], tabs: &[[f64; 2]]) -> Vec<Pt> {
    let (ca, sa) = (cos(a), sin(a));
    let rr = |s: f64, d: f64| p(w - s * ca + d * sa, y0 + s * sa + d * ca);
    let ll = |s: f64, d: f64| p(s * ca - d * sa, y0 + s * sa + d * ca);
    let mut out = vec![];
    for &[s1, s2] in tabs {
        out.extend([rr(s1, 0.0), rr(s1, t), rr(s2, t), rr(s2, 0.0)]);
    }
    out.extend_from_slice(top);
    for &[s1, s2] in tabs.iter().rev() {
        out.extend([ll(s2, 0.0), ll(s2, t), ll(s1, t), ll(s1, 0.0)]);
    }
    out
}

struct Edge {
    depth: f64,
    path: Vec<Pt>,
    holes: Vec<Vec<Pt>>,
}

/// Verzierte Traufkante der Länge len: Weg entlang der Kante (x ≤ 0 = nach außen), Tiefe und Löcher
fn eave_edge(style: &str, len: f64, t: f64, count: f64) -> Edge {
    if style == "plain" || len < 6.0 {
        return Edge { depth: 0.0, path: vec![], holes: vec![] };
    }
    let n = if count > 0.0 { mx(1.0, js_round(count)) } else { mx(3.0, js_round(len / mx(4.0, mn(14.0, 2.2 * t + 2.0)))) };
    let pp = len / n;
    let amp = match style {
        "scallops" | "holes" => pp / 2.0,
        "points" | "petals" => pp * 0.6,
        "teeth" => pp * 0.45,
        _ => pp * 0.35,
    };
    let dep = |y: f64| -> f64 {
        let u = mn(1.0, mx(0.0, (y % pp) / pp));
        let yl = u * pp;
        match style {
            "scallops" | "holes" => mx(0.0, jsmath::pow(pp / 2.0, 2.0) - jsmath::pow(yl - pp / 2.0, 2.0)).sqrt(),
            "points" => amp * (1.0 - (2.0 * u - 1.0).abs()),
            "teeth" => amp * mn(1.0, mx(0.0, (0.5 - (u - 0.5).abs()) / 0.2)),
            "waves" => amp * (0.5 - 0.5 * cos(2.0 * PI * u)),
            _ => amp * jsmath::pow(sin(PI * u), 0.6),
        }
    };
    let steps = match style {
        "points" => 2.0,
        "teeth" => 10.0,
        _ => 24.0,
    };
    let mut path: Vec<Pt> = vec![];
    let mut i = 0.0;
    while i < n {
        let mut j = 0.0;
        while j < steps {
            let y = (i + j / steps) * pp;
            path.push(p(-dep(y), y));
            j += 1.0;
        }
        i += 1.0;
    }
    path.push(p(0.0, len));
    let clean: Vec<Pt> = (0..path.len()).filter(|&i| i == 0 || hypot2(path[i].x - path[i - 1].x, path[i].y - path[i - 1].y) > 1e-9).map(|i| path[i]).collect();
    let mut holes = vec![];
    if style == "holes" && amp > 2.0 {
        let mut i = 0.0;
        while i < n {
            holes.push(circle(-amp * 0.45, (i + 0.5) * pp, amp * 0.3, 20));
            i += 1.0;
        }
    }
    Edge { depth: amp, path: clean, holes }
}

struct Roof {
    l: Panel,
    r: Panel,
    tabs: Vec<[f64; 2]>,
    dd: f64,
    dr: f64,
}

fn build_roof(o: &BirdhouseOptions, with_plate: bool) -> Roof {
    let dm = bird_dims(o, o.door);
    let (t, a, w, d, hs, zr, ov) = (dm.t, dm.a, dm.w, dm.d, dm.hs, dm.zr, dm.ov);
    let (ca, sa, ta) = (cos(a), sin(a), tan(a));
    let dr = d + 2.0 * ov;
    let (ll, lr, s_r, o_r): (f64, f64, f64, V3);
    if with_plate {
        ll = (w / 2.0 - t / 2.0 + ov) / ca;
        lr = ll;
        s_r = (w / 2.0 - t / 2.0) / ca;
        o_r = [w / 2.0 + t / 2.0, -ov, zr - (t / 2.0) * ta];
    } else {
        let s0 = mx(0.0, t / tan(2.0 * a));
        let e = t / sin(2.0 * a);
        ll = (w / 2.0 + ov) / ca + e;
        lr = (w / 2.0 + ov) / ca - s0;
        s_r = (w / 2.0) / ca - s0;
        o_r = [w / 2.0 + s0 * ca, -ov, zr - s0 * sa];
    }
    let tabs = slope_tabs(o, s_r);
    let style = o.roof_edge.as_deref().filter(|e| ROOF_EDGES.contains(e)).unwrap_or("plain");
    let edge = eave_edge(style, dr, t, o.edge_count.unwrap_or(0.0));
    let dd = edge.depth;
    let s_off = ov / ca;
    let slots = |x: &dyn Fn(f64) -> f64| -> Vec<Vec<Pt>> {
        tabs.iter()
            .flat_map(|&[s1, s2]| {
                [ov, ov + d - t].map(|y0| {
                    let (xa, xb) = (mn(x(s1), x(s2)), mx(x(s1), x(s2)));
                    vec![p(xa, y0), p(xb, y0), p(xb, y0 + t), p(xa, y0 + t)]
                })
            })
            .collect()
    };
    let lpts: Vec<Pt> = if dd > 0.0 {
        let mut v = vec![p(dd, 0.0), p(ll + dd, 0.0), p(ll + dd, dr)];
        let rev: Vec<Pt> = edge.path.iter().rev().map(|q| p(dd + q.x, q.y)).collect();
        v.extend_from_slice(&rev[..rev.len().saturating_sub(1)]);
        v
    } else {
        vec![p(0.0, 0.0), p(ll, 0.0), p(ll, dr), p(0.0, dr)]
    };
    let mut l_holes = slots(&|s| dd + s_off + s);
    l_holes.extend(edge.holes.iter().map(|h| h.iter().map(|q| p(dd + q.x, q.y)).collect::<Vec<_>>()));
    let l = panel("roofL", ll + dd, dr, lpts, Some(l_holes), Some(Place { o: [-ov - dd * ca, -ov, hs - ov * ta - dd * sa], u: [ca, 0.0, sa], v: [0.0, 1.0, 0.0], n: [-sa, 0.0, ca] }));
    let rpts: Vec<Pt> = if dd > 0.0 {
        let mut v = vec![p(0.0, 0.0)];
        v.extend(edge.path.iter().map(|q| p(lr - q.x, q.y)));
        v.push(p(0.0, dr));
        v
    } else {
        vec![p(0.0, 0.0), p(lr, 0.0), p(lr, dr), p(0.0, dr)]
    };
    let mut r_holes = slots(&|s| s_r - s);
    r_holes.extend(edge.holes.iter().map(|h| h.iter().map(|q| p(lr - q.x, q.y)).collect::<Vec<_>>()));
    let r = panel("roofR", lr + dd, dr, rpts, Some(r_holes), Some(Place { o: o_r, u: [ca, 0.0, -sa], v: [0.0, 1.0, 0.0], n: [sa, 0.0, ca] }));
    Roof { l, r, tabs, dd, dr }
}

/// Platten ohne Schnittspalt
fn raw_bird(o: &BirdhouseOptions) -> Result<Vec<Panel>, String> {
    if is_orn(o) {
        return ornament_panels(o);
    }
    let dm = bird_dims(o, o.door);
    let (t, a, s, w, d, hs, zr, ov, pin_d) = (dm.t, dm.a, dm.s, dm.w, dm.d, dm.hs, dm.zr, dm.ov, dm.pin_d);
    let f = mx(t, o.finger);
    let pr = |l: f64, corner: bool, odd: bool, fingers: bool| profile(l, t, f, corner, odd, fingers);
    let mut panels: Vec<Panel> = vec![];
    let spot = hole_spot(o);
    let entry = |cx: f64| -> Vec<Vec<Pt>> {
        let mut hl = vec![circle(cx, spot.zc, spot.r, 64)];
        if o.perch {
            hl.push(circle(cx, spot.zp, PERCH_D / 2.0, 32));
        }
        hl
    };
    let mut roof = build_roof(o, false);
    let top = gable_top(w, hs, a, t, &[p(w / 2.0, zr)], &roof.tabs);

    // Vorne/hinten besitzen die Eck-Würfel und beginnen mit einem Finger nach außen (odd = false), sonst hinge der Würfel
    // nur an einer Spitze; Seiten und Boden haben an diesen Kanten deshalb zuerst eine Lücke (odd = true)
    let back = outline(w, hs, t, &pr(w, true, false, true), &pr(hs, true, false, true), &rect_seg(w, true), &pr(hs, true, false, true));
    panels.push(panel("back", w, zr, insert_top(&back, w, hs, &top), None, Some(across(0.0, d - t, 0.0))));

    if !o.door {
        let front = outline(w, hs, t, &pr(w, true, false, true), &pr(hs, true, false, true), &rect_seg(w, true), &pr(hs, true, false, true));
        panels.push(panel("front", w, zr, insert_top(&front, w, hs, &top), Some(entry(w / 2.0)), Some(across(0.0, 0.0, 0.0))));
        let side = outline(d, hs, t, &pr(d, false, true, true), &pr(hs, false, true, true), &pr(d, false, true, false), &pr(hs, false, true, true));
        panels.push(panel("left", d, hs, side.clone(), None, Some(along(0.0, 0.0, 0.0))));
        panels.push(panel("right", d, hs, side, None, Some(along(w - t, 0.0, 0.0))));
        let bottom = outline(w, d, t, &pr(w, false, true, true), &pr(d, false, false, true), &pr(w, false, true, true), &pr(d, false, false, true));
        panels.push(panel("bottom", w, d, bottom, None, Some(flat(0.0, 0.0, 0.0))));
    } else {
        // Mit Klappe: vorne gibt es keine Zinken; der Boden beginnt hinter der Klappe
        let db = d - s;
        let mut sb = vec![Seg { a: 0.0, b: s, out: true }];
        sb.extend(shift(&own_first(&pr(db, false, true, true), t, true), s));
        let side_bottom = merge(&sb);
        let side_top = merge(&[Seg { a: 0.0, b: d - t, out: true }, Seg { a: d - t, b: d, out: false }]);
        let side = outline(d, hs, t, &side_bottom, &pr(hs, false, true, true), &side_top, &rect_seg(hs, true));
        let px = s + t / 2.0;
        let pins = vec![circle(px, hs - mx(8.0, 2.0 * pin_d), pin_d / 2.0, 24), circle(px, t + mx(8.0, 2.0 * pin_d), pin_d / 2.0, 24)];
        panels.push(panel("left", d, hs, side.clone(), Some(pins.clone()), Some(along(0.0, 0.0, 0.0))));
        panels.push(panel("right", d, hs, side, Some(pins), Some(along(w - t, 0.0, 0.0))));
        let bottom = outline(w, db, t, &rect_seg(w, false), &pr(db, false, false, true), &pr(w, false, true, true), &pr(db, false, false, true));
        panels.push(panel("bottom", w, db, bottom, None, Some(flat(0.0, s, 0.0))));
        // Klappe: zwischen den Seitenwänden, unten bündig, oben CLEAR unter dem Dach
        let (x0, x1) = (t + CLEAR, w - t - CLEAR);
        let dw = x1 - x0;
        let ta = tan(a);
        let dz = CLEAR / cos(a);
        let roof_z = |x: f64| hs + mn(x, w - x) * ta - dz;
        let door = vec![p(0.0, 0.0), p(dw, 0.0), p(dw, roof_z(x1)), p(w / 2.0 - x0, zr - dz), p(0.0, roof_z(x0))];
        panels.push(panel("door", dw, zr - dz, door, Some(entry(w / 2.0 - x0)), Some(across(x0, s, 0.0))));
        let front = |h: &Vec<Pt>| h.len() == 4 && (h[0].y - ov).abs() < 1e-9;
        for pn in [&mut roof.l, &mut roof.r] {
            if let Some(hs) = pn.holes.as_mut() {
                hs.retain(|h| !front(h));
            }
        }
    }

    // Aufhänge-Löcher: je eins vorne und hinten im Überstand, nahe am First
    let hr = HANG_D / 2.0;
    if o.hang && ov >= 2.0 * hr + 4.0 {
        for y in [ov / 2.0, roof.dr - ov / 2.0] {
            roof.l.holes.get_or_insert_with(Vec::new).push(circle(roof.dd + (w / 2.0 + ov) / cos(a) - hr - 4.0, y, hr, 24));
            roof.r.holes.get_or_insert_with(Vec::new).push(circle(hr + 4.0, y, hr, 24));
        }
    }
    panels.push(roof.l);
    panels.push(roof.r);

    if o.vent {
        for n in ["left", "right"] {
            let pn = panels.iter_mut().find(|q| q.name == n).ok_or("TypeError")?;
            let (r, y) = (3.0, hs - t - 8.0);
            if y - r > t + 10.0 {
                let hl = pn.holes.get_or_insert_with(Vec::new);
                hl.push(circle(s + (d - s) / 3.0, y, r, 24));
                hl.push(circle(s + (2.0 * (d - s)) / 3.0, y, r, 24));
            }
        }
    }
    if o.drain {
        let b = panels.iter_mut().find(|q| q.name == "bottom").ok_or("TypeError")?;
        let m = 3.0 * t + 6.0;
        let y0 = if o.door { t } else { 0.0 };
        if b.w > 2.0 * m + 10.0 && b.h - y0 > 2.0 * m + 10.0 {
            let (bw, bh) = (b.w, b.h);
            b.holes = Some([[m, y0 + m], [bw - m, y0 + m], [bw - m, bh - m], [m, bh - m]].iter().map(|&[x, y]| circle(x, y, 2.5, 24)).collect());
        }
    }
    Ok(panels)
}

fn to_xy(v: &[Pt]) -> Vec<[f64; 2]> {
    v.iter().map(|q| [q.x, q.y]).collect()
}
fn from_xy(v: &[[f64; 2]]) -> Vec<Pt> {
    v.iter().map(|q| p(q[0], q[1])).collect()
}

/// Alle Platten; Schnittspalt: Umriss um kerf/2 nach außen, Löcher um kerf/2 nach innen
pub fn birdhouse_panels(o: &BirdhouseOptions) -> Result<Vec<Panel>, String> {
    let mut panels = raw_bird(o)?;
    if o.kerf > 0.0 {
        for pn in panels.iter_mut() {
            let loops = offset_polygon(&to_xy(&pn.pts), o.kerf / 2.0, 0.005);
            if let Some(l) = loops.first() {
                pn.pts = from_xy(l);
            }
            if let Some(hs) = &pn.holes {
                pn.holes = Some(hs.iter().filter_map(|hl| offset_polygon(&to_xy(hl), -o.kerf / 2.0, 0.005).first().map(|l| from_xy(l))).collect());
            }
        }
    }
    // Zapfen, Verzierungen und der Schnittspalt können über x = 0 / y = 0 hinausragen: Platte so verschieben, dass sie bei 0 beginnt
    for pn in panels.iter_mut() {
        let (mxv, myv) = (min_of(&pn.pts, |q| q.x), min_of(&pn.pts, |q| q.y));
        if mxv < 0.0 || myv < 0.0 {
            let (dx, dy) = (mn(0.0, mxv), mn(0.0, myv));
            let mv = |r: &[Pt]| -> Vec<Pt> { r.iter().map(|q| p(q.x - dx, q.y - dy)).collect() };
            pn.pts = mv(&pn.pts);
            if let Some(hs) = &pn.holes {
                pn.holes = Some(hs.iter().map(|h| mv(h)).collect());
            }
            if let Some(at) = pn.at {
                let o3: V3 = [0, 1, 2].map(|k| at.o[k] + at.u[k] * dx + at.v[k] * dy);
                pn.at = Some(Place { o: o3, ..at });
            }
        }
        pn.w = max_of(&pn.pts, |q| q.x);
        pn.h = max_of(&pn.pts, |q| q.y);
    }
    Ok(panels)
}

fn world_pt(at: &Place, x: f64, y: f64, s: f64) -> V3 {
    [0, 1, 2].map(|k| at.o[k] + at.u[k] * x + at.v[k] * y + at.n[k] * s)
}

/// Fertige Größe mit Dach (Breite X, Tiefe Y, Höhe Z)
pub fn birdhouse_size(o: &BirdhouseOptions) -> Result<Value, String> {
    let t = mx(0.5, o.t);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for pn in raw_bird(o)? {
        if let Some(at) = pn.at {
            for q in &pn.pts {
                for s in [0.0, t] {
                    let v = world_pt(&at, q.x, q.y, s);
                    for k in 0..3 {
                        lo[k] = mn(lo[k], v[k]);
                        hi[k] = mx(hi[k], v[k]);
                    }
                }
            }
        }
    }
    Ok(json!({ "W": hi[0] - lo[0], "D": hi[1] - lo[1], "H": hi[2] - lo[2] }))
}

// ---------- Formen (selbst gezeichnet) ----------

fn signed_area(v: &[Pt]) -> f64 {
    let n = v.len();
    (0..n).fold(0.0, |s, i| {
        let (q, nx) = (v[i], v[(i + 1) % n]);
        s + q.x * nx.y - nx.x * q.y
    }) / 2.0
}
fn ccw(v: Vec<Pt>) -> Vec<Pt> {
    if signed_area(&v) < 0.0 {
        v.into_iter().rev().collect()
    } else {
        v
    }
}
fn poly(xy: &[[f64; 2]]) -> Vec<Pt> {
    from_xy(xy)
}
fn to_mp(v: &[Pt]) -> Multi {
    vec![vec![to_xy(v)]]
}
/// Flächen vereinigen, größter Umriss (gegen den Uhrzeigersinn, ohne doppelten Endpunkt)
fn unite(parts: &[Vec<Pt>]) -> Result<Vec<Pt>, String> {
    let m = polyclip::run(Op::Union, &parts.iter().map(|q| to_mp(q)).collect::<Vec<_>>())?;
    let (mut best, mut ba): (Vec<Pt>, f64) = (vec![], -1.0);
    for pg in &m {
        let mut r = from_xy(&pg[0]);
        if r.len() > 1 && hypot2(r[0].x - r[r.len() - 1].x, r[0].y - r[r.len() - 1].y) < 1e-9 {
            r.pop();
        }
        let ar = signed_area(&r).abs();
        if ar > ba {
            ba = ar;
            best = r;
        }
    }
    Ok(ccw(best))
}
/// Kleinster Abstand eines Punktes zum Umriss
fn free_radius(v: &[Pt], x: f64, y: f64) -> f64 {
    let mut d = f64::INFINITY;
    let n = v.len();
    for i in 0..n {
        let (a, b) = (v[i], v[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l2 = dx * dx + dy * dy;
        let l2 = if l2 == 0.0 || l2.is_nan() { 1.0 } else { l2 };
        let u = mx(0.0, mn(1.0, ((x - a.x) * dx + (y - a.y) * dy) / l2));
        d = mn(d, hypot2(a.x + u * dx - x, a.y + u * dy - y));
    }
    d
}
fn ring(cx: f64, cy: f64, r: f64, n: usize) -> Vec<Pt> {
    circle(cx, cy, r, n)
}
fn star_pts(cx: f64, cy: f64, rr_out: f64, rr_in: f64, n: usize) -> Vec<Pt> {
    (0..2 * n)
        .map(|i| {
            let u = PI / 2.0 + (PI * i as f64) / n as f64;
            let rr = if i % 2 == 1 { rr_in } else { rr_out };
            p(cx + rr * cos(u), cy + rr * sin(u))
        })
        .collect()
}
/// Herzkurve: Breite 32 k, Spitze unten
fn heart_pts(k: f64, dy: f64) -> Vec<Pt> {
    ccw((0..72)
        .map(|i| {
            let u = (2.0 * PI * i as f64) / 72.0;
            p(k * 16.0 * jsmath::pow(sin(u), 3.0), dy + k * (13.0 * cos(u) - 5.0 * cos(2.0 * u) - 2.0 * cos(3.0 * u) - cos(4.0 * u)))
        })
        .collect())
}
/// Tannenbaum aus drei Dreiecken und Stamm
fn fir_tree(top: f64) -> Vec<Vec<Pt>> {
    vec![
        poly(&[[-0.5, 0.12], [0.5, 0.12], [0.0, 0.5]]),
        poly(&[[-0.4, 0.36], [0.4, 0.36], [0.0, 0.72]]),
        poly(&[[-0.28, 0.6], [0.28, 0.6], [0.0, top]]),
        poly(&[[-0.08, 0.0], [0.08, 0.0], [0.08, 0.16], [-0.08, 0.16]]),
    ]
}

/// Einflugloch-Form (beliebige Größe)
fn entrance_raw(e: &str) -> Result<Vec<Pt>, String> {
    Ok(match e {
        "square" => poly(&[[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]),
        "arch" => {
            let mut pts = poly(&[[-1.0, -1.2], [1.0, -1.2]]);
            for i in 0..=24 {
                let a = (PI * i as f64) / 24.0;
                pts.push(p(cos(a), 0.2 + sin(a)));
            }
            pts
        }
        "heart" => heart_pts(1.0 / 16.0, 0.0),
        "triangle" => poly(&[[-1.0, -0.87], [1.0, -0.87], [0.0, 0.87]]),
        "pentagon" => (0..5)
            .map(|i| {
                let u = PI / 2.0 + (2.0 * PI * i as f64) / 5.0;
                p(cos(u), sin(u))
            })
            .collect(),
        "star" => star_pts(0.0, 0.0, 1.0, 0.45, 5),
        "diamond" => poly(&[[0.0, -1.3], [1.0, 0.0], [0.0, 1.3], [-1.0, 0.0]]),
        "flower" => (0..128)
            .map(|i| {
                let u = (2.0 * PI * i as f64) / 128.0;
                let r = 0.78 + 0.22 * cos(8.0 * u);
                p(r * cos(u), r * sin(u))
            })
            .collect(),
        "leaf" => {
            let mut pts = vec![];
            for i in 0..=24 {
                let y = -1.0 + (2.0 * i as f64) / 24.0;
                pts.push(p(1.0 - y * y, 1.3 * y));
            }
            for i in (1..=23).rev() {
                let y = -1.0 + (2.0 * i as f64) / 24.0;
                pts.push(p(-(1.0 - y * y), 1.3 * y));
            }
            pts
        }
        "tree" => unite(&fir_tree(0.92))?,
        "clover" => unite(&[ring(0.5, 0.0, 0.5, 48), ring(-0.5, 0.0, 0.5, 48), ring(0.0, 0.5, 0.5, 48), ring(0.0, -0.5, 0.5, 48), poly(&[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]])])?,
        _ => ring(0.0, 0.0, 1.0, 64),
    })
}
/// Form des Einfluglochs mit der Breite 2 r, Mitte (der umgebenden Box) bei (cx, cz)
fn entrance_shape(e: &str, cx: f64, cz: f64, r: f64) -> Result<Vec<Pt>, String> {
    let v = entrance_raw(e)?;
    let (x0, x1, y0, y1) = (min_of(&v, |q| q.x), max_of(&v, |q| q.x), min_of(&v, |q| q.y), max_of(&v, |q| q.y));
    let k = (2.0 * r) / (x1 - x0);
    let (mxv, myv) = ((x1 + x0) / 2.0, (y1 + y0) / 2.0);
    Ok(ccw(v.iter().map(|q| p(cx + (q.x - mxv) * k, cz + (q.y - myv) * k)).collect()))
}
fn entrance_h(e: &str, r: f64) -> Result<f64, String> {
    let s = entrance_shape(e, 0.0, 0.0, r)?;
    Ok(max_of(&s, |q| q.y) - min_of(&s, |q| q.y))
}

/// Aufhänger (oben auf der Firstplatte), etwa 1 hoch und 1 breit, unten bei y = 0; dazu die Mitte des Lochs
fn hanger_raw(h: &str) -> Result<(Vec<Pt>, f64, f64), String> {
    Ok(match h {
        "heart" => (heart_pts(1.0 / 32.0, 0.56), 0.0, 0.52),
        "star" => (star_pts(0.0, 0.5, 0.55, 0.27, 5), 0.0, 0.5),
        "crown" => (
            unite(&[
                poly(&[[-0.5, 0.0], [0.5, 0.0], [0.55, 0.85], [0.28, 0.5], [0.0, 0.95], [-0.28, 0.5], [-0.55, 0.85]]),
                ring(0.55, 0.85, 0.08, 16),
                ring(0.0, 0.95, 0.08, 16),
                ring(-0.55, 0.85, 0.08, 16),
            ])?,
            0.0,
            0.28,
        ),
        "wings" => {
            let wing = |sg: f64| poly(&[[0.15, 0.35], [0.6, 0.5], [0.98, 0.95], [0.78, 0.66], [0.9, 0.7], [0.66, 0.46], [0.76, 0.42], [0.35, 0.25]].map(|[x, y]| [sg * x, y]));
            (unite(&[ring(0.0, 0.55, 0.34, 48), ccw(wing(1.0)), ccw(wing(-1.0)), poly(&[[-0.15, 0.0], [0.15, 0.0], [0.15, 0.4], [-0.15, 0.4]])])?, 0.0, 0.55)
        }
        "tree" => {
            let mut parts = fir_tree(0.95);
            parts.push(ring(0.0, 1.02, 0.19, 32));
            (unite(&parts)?, 0.0, 1.02)
        }
        _ => (ring(0.0, 0.5, 0.5, 48), 0.0, 0.5),
    })
}

// ---------- Anhänger (Mini-Vogelhaus) ----------

struct OrnOpts {
    hanger: String,
    entrance: String,
    base: String,
    m: f64,
    frame: bool,
}
fn orn_opts(o: &BirdhouseOptions) -> OrnOpts {
    let pick = |v: &Option<String>, list: &[&str], d: &str| -> String { v.as_deref().filter(|x| list.contains(x)).unwrap_or(d).to_string() };
    OrnOpts {
        hanger: pick(&o.hanger, &HANGERS, "ring"),
        entrance: pick(&o.entrance, &ENTRANCES, "circle"),
        base: pick(&o.base, &BASES, "rect"),
        m: mx(0.0, o.base_margin.unwrap_or(5.0)),
        frame: o.frame == Some(true) && o.entrance.as_deref() != Some("none"),
    }
}
fn frame_w(t: f64) -> f64 {
    mx(2.0, 0.8 * t)
}

struct OrnSpot {
    r: f64,
    eh: f64,
    fw: f64,
    zc: f64,
    zp: f64,
    floor: f64,
}
fn orn_spot(o: &BirdhouseOptions) -> Result<OrnSpot, String> {
    let dm = bird_dims(o, o.door);
    let oo = orn_opts(o);
    let r = mx(1.5, o.hole / 2.0);
    let eh = entrance_h(if oo.entrance == "none" { "circle" } else { &oo.entrance }, r)?;
    let fw = if oo.frame { frame_w(dm.t) } else { 0.0 };
    let gap = mx(1.5, dm.t / 2.0);
    let zc = mn(dm.hs * 0.55, dm.hs - gap - fw - eh / 2.0);
    let zp = zc - eh / 2.0 - fw - ORN_PERCH_D / 2.0 - 1.5;
    Ok(OrnSpot { r, eh, fw, zc, zp, floor: zc - eh / 2.0 - fw })
}

fn orn_problem(o: &BirdhouseOptions) -> &'static str {
    let dm = bird_dims(o, o.door);
    let t = dm.t;
    let oo = orn_opts(o);
    if !(o.t > 0.0) || o.w < 3.0 * t + 6.0 || o.d < 3.0 * t + 6.0 || o.h < 3.0 * t + 6.0 {
        return "small";
    }
    if oo.entrance == "none" {
        return "";
    }
    let Ok(sp) = orn_spot(o) else { return "" };
    if 2.0 * (sp.r + sp.fw) > dm.w - 2.0 * t - 2.0 {
        return "holeWide";
    }
    if sp.zc - sp.eh / 2.0 - sp.fw < mx(1.5, t / 2.0) {
        return "holeLow";
    }
    ""
}

struct PathPt {
    x: f64,
    y: f64,
    nx: f64,
    ny: f64,
}

/// Abgerundetes Rechteck als Punktfolge mit Außen-Normale, etwa alle `step` mm ein Punkt
fn rounded_path(x0: f64, y0: f64, x1: f64, y1: f64, rad: f64, step: f64) -> Vec<PathPt> {
    let rad = mx(0.0, mn(mn(rad, (x1 - x0) / 2.0), (y1 - y0) / 2.0));
    let mut out: Vec<PathPt> = vec![];
    let line = |out: &mut Vec<PathPt>, ax: f64, ay: f64, bx: f64, by: f64, nx: f64, ny: f64| {
        let n = mx(1.0, (hypot2(bx - ax, by - ay) / step).ceil());
        let mut i = 0.0;
        while i < n {
            out.push(PathPt { x: ax + ((bx - ax) * i) / n, y: ay + ((by - ay) * i) / n, nx, ny });
            i += 1.0;
        }
    };
    let arc = |out: &mut Vec<PathPt>, cx: f64, cy: f64, a0: f64| {
        if rad < 1e-9 {
            return;
        }
        let n = mx(2.0, (((PI / 2.0) * rad) / step).ceil());
        let mut i = 0.0;
        while i < n {
            let a = a0 + ((PI / 2.0) * i) / n;
            out.push(PathPt { x: cx + rad * cos(a), y: cy + rad * sin(a), nx: cos(a), ny: sin(a) });
            i += 1.0;
        }
    };
    line(&mut out, x0 + rad, y0, x1 - rad, y0, 0.0, -1.0);
    arc(&mut out, x1 - rad, y0 + rad, -PI / 2.0);
    line(&mut out, x1, y0 + rad, x1, y1 - rad, 1.0, 0.0);
    arc(&mut out, x1 - rad, y1 - rad, 0.0);
    line(&mut out, x1 - rad, y1, x0 + rad, y1, 0.0, 1.0);
    arc(&mut out, x0 + rad, y1 - rad, PI / 2.0);
    line(&mut out, x0, y1 - rad, x0, y0 + rad, -1.0, 0.0);
    arc(&mut out, x0 + rad, y0 + rad, PI);
    out
}

/// Rechteck bw × bd mit ausgeklinkten (notched) oder nach innen gerundeten (concave) Ecken
fn corner_cut(shape: &str, bw: f64, bd: f64, c: f64) -> Vec<Pt> {
    let mut out: Vec<Pt> = vec![];
    for (cx, cy, a0) in [(0.0, 0.0, 0.0), (bw, 0.0, PI / 2.0), (bw, bd, PI), (0.0, bd, (3.0 * PI) / 2.0)] {
        let p1 = p(cx + c * cos(a0 + PI / 2.0), cy + c * sin(a0 + PI / 2.0));
        let p0 = p(cx + c * cos(a0), cy + c * sin(a0));
        if shape == "notched" {
            out.extend([p1, p(p1.x + p0.x - cx, p1.y + p0.y - cy), p0]);
        } else {
            for i in 0..=10 {
                let a = a0 + PI / 2.0 - (PI / 2.0) * (i as f64 / 10.0);
                out.push(p(cx + c * cos(a), cy + c * sin(a)));
            }
        }
    }
    let kept: Vec<Pt> = (0..out.len()).filter(|&i| i == 0 || hypot2(out[i].x - out[i - 1].x, out[i].y - out[i - 1].y) > 1e-9).map(|i| out[i]).collect();
    ccw(kept)
}

/// Grundplatte um die Grundfläche W × D: Umriss in eigenen Koordinaten, deren Ursprung in der Welt bei (x0, y0) liegt
fn base_plate(shape: &str, w: f64, d: f64, m: f64) -> (f64, f64, Vec<Pt>) {
    let (bw, bd) = (w + 2.0 * m, d + 2.0 * m);
    let polar = |f: &dyn Fn(f64) -> f64| -> (f64, f64, Vec<Pt>) {
        let r0 = hypot2(w / 2.0, d / 2.0) + m;
        let rs: Vec<f64> = (0..192).map(|i| r0 + f((2.0 * PI * i as f64) / 192.0)).collect();
        let ext = rs.iter().fold(f64::NEG_INFINITY, |a, &b| mx(a, b));
        let pts = rs.iter().enumerate().map(|(i, &r)| {
            let u = (2.0 * PI * i as f64) / 192.0;
            p(ext + r * cos(u), ext + r * sin(u))
        });
        (w / 2.0 - ext, d / 2.0 - ext, pts.collect())
    };
    let amp = mx(2.0, m * 0.8);
    match shape {
        "oval" => {
            let (a, b) = ((w / 2.0 + m) * SQRT_2, (d / 2.0 + m) * SQRT_2);
            let pts = (0..96)
                .map(|i| {
                    let u = (2.0 * PI * i as f64) / 96.0;
                    p(a + a * cos(u), b + b * sin(u))
                })
                .collect();
            (w / 2.0 - a, d / 2.0 - b, pts)
        }
        "wave" => {
            let a2 = mx(1.5, m * 0.6);
            let path = rounded_path(a2, a2, a2 + bw, a2 + bd, mx(a2, mn(bw, bd) / 5.0), 0.4);
            let n = path.len() as f64;
            let waves = mx(8.0, js_round((2.0 * (bw + bd)) / mx(6.0, 4.0 * a2)));
            let pts = path
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let k = a2 * sin((PI * waves * i as f64) / n).abs();
                    p(q.x + q.nx * k, q.y + q.ny * k)
                })
                .collect();
            (-m - a2, -m - a2, pts)
        }
        "circle" => polar(&|_| 0.0),
        "flower" => polar(&|u| amp * jsmath::pow(cos(3.0 * u).abs(), 0.7)),
        "rosette" => polar(&|u| amp * 0.5 * cos(8.0 * u).abs()),
        "notched" | "concave" => (-m, -m, corner_cut(shape, bw, bd, mx(0.5, m * 0.85))),
        _ => {
            let pts = if shape == "round" {
                rounded_path(0.0, 0.0, bw, bd, mn(bw, bd) / 4.0, 0.8).iter().map(|q| p(q.x, q.y)).collect()
            } else {
                vec![p(0.0, 0.0), p(bw, 0.0), p(bw, bd), p(0.0, bd)]
            };
            (-m, -m, pts)
        }
    }
}

fn ornament_panels(o: &BirdhouseOptions) -> Result<Vec<Panel>, String> {
    let dm = bird_dims(o, false);
    let (t, a, w, d, hs, zr, ov) = (dm.t, dm.a, dm.w, dm.d, dm.hs, dm.zr, dm.ov);
    let oo = orn_opts(o);
    let f = mx(t, o.finger);
    let pr = |l: f64, corner: bool, odd: bool, fingers: bool| profile(l, t, f, corner, odd, fingers);
    let (ta, ca) = (tan(a), cos(a));
    let mut panels: Vec<Panel> = vec![];
    let tabbed = oo.base != "none";
    let plate = oo.hanger != "none";
    let z0 = if tabbed { t } else { 0.0 };
    let big_h = hs + z0;
    let bottom_edge = |l: f64, corner: bool, odd: bool| if tabbed { pr(l, false, true, true) } else { pr(l, corner, odd, true) };
    let roof = build_roof(o, plate);

    // Firstplatte mit Aufhänger: steckt in einem Schlitz (Breite t) oben in beiden Giebeln
    let zr0 = zr - (t / 2.0) * ta;
    let k = mx(0.5, mn(3.0 * t, 0.6 * (zr0 - hs)));
    let zb = zr0 - k;
    let apex = if !plate {
        vec![p(w / 2.0, zr + z0)]
    } else {
        vec![p(w / 2.0 + t / 2.0, zr0 + z0), p(w / 2.0 + t / 2.0, zb + z0), p(w / 2.0 - t / 2.0, zb + z0), p(w / 2.0 - t / 2.0, zr0 + z0)]
    };
    let top = gable_top(w, big_h, a, t, &apex, &roof.tabs);

    let spot = orn_spot(o)?;
    let mut holes: Vec<Vec<Pt>> = vec![];
    if oo.entrance != "none" {
        holes.push(entrance_shape(&oo.entrance, w / 2.0, spot.zc + z0, spot.r)?);
        if o.perch && spot.zp - ORN_PERCH_D / 2.0 > 1.0 {
            holes.push(circle(w / 2.0, spot.zp + z0, ORN_PERCH_D / 2.0, 24));
        }
    }
    let fb = |name: &str, y: f64, hl: Option<Vec<Vec<Pt>>>| -> Panel {
        let pts = outline(w, big_h, t, &bottom_edge(w, true, false), &pr(big_h, true, false, true), &rect_seg(w, true), &pr(big_h, true, false, true));
        panel(name, w, zr + z0, insert_top(&pts, w, big_h, &top), hl, Some(across(0.0, y, -z0)))
    };
    panels.push(fb("front", 0.0, Some(holes)));
    panels.push(fb("back", d - t, None));
    let side = outline(d, big_h, t, &bottom_edge(d, false, true), &pr(big_h, false, true, true), &pr(d, false, true, false), &pr(big_h, false, true, true));
    panels.push(panel("left", d, big_h, side.clone(), None, Some(along(0.0, 0.0, -z0))));
    panels.push(panel("right", d, big_h, side, None, Some(along(w - t, 0.0, -z0))));

    if tabbed {
        // Grundplatte mit Schlitzen genau unter den Zapfen der Wände
        let (bx0, by0, bpts) = base_plate(&oo.base, w, d, mx(mx(oo.m, 2.0), 0.7 * t));
        let mut slots: Vec<Vec<Pt>> = vec![];
        let mut sl = |x0: f64, y0: f64, x1: f64, y1: f64| slots.push(vec![p(x0 - bx0, y0 - by0), p(x1 - bx0, y0 - by0), p(x1 - bx0, y1 - by0), p(x0 - bx0, y1 - by0)]);
        for g in pr(w, false, true, true).iter().filter(|g| g.out) {
            sl(g.a, 0.0, g.b, t);
            sl(g.a, d - t, g.b, d);
        }
        for g in pr(d, false, true, true).iter().filter(|g| g.out) {
            sl(0.0, g.a, t, g.b);
            sl(w - t, g.a, w, g.b);
        }
        let (pw, ph) = (max_of(&bpts, |q| q.x) - min_of(&bpts, |q| q.x), max_of(&bpts, |q| q.y) - min_of(&bpts, |q| q.y));
        panels.push(panel("base", pw, ph, bpts, Some(slots), Some(flat(bx0, by0, -t))));
    } else {
        let bottom = outline(w, d, t, &pr(w, false, true, true), &pr(d, false, false, true), &pr(w, false, true, true), &pr(d, false, false, true));
        panels.push(panel("bottom", w, d, bottom, None, Some(flat(0.0, 0.0, 0.0))));
    }

    if oo.frame && oo.entrance != "none" {
        // Zierrahmen: Einflug-Form um die Rahmenbreite vergrößert, außen auf die Front geklebt
        let inner = entrance_shape(&oo.entrance, w / 2.0, spot.zc, spot.r)?;
        if let Some(outer) = offset_polygon(&to_xy(&inner), spot.fw, 0.005).first().map(|l| from_xy(l)) {
            let (bx, bz) = (min_of(&outer, |q| q.x), min_of(&outer, |q| q.y));
            let mv = |v: &[Pt]| -> Vec<Pt> { v.iter().map(|q| p(q.x - bx, q.y - bz)).collect() };
            panels.push(panel("frame", max_of(&outer, |q| q.x) - bx, max_of(&outer, |q| q.y) - bz, mv(&outer), Some(vec![mv(&inner)]), Some(across(bx, -t, bz))));
        }
    }

    let dr = roof.dr;
    panels.push(roof.l);
    panels.push(roof.r);
    if !plate {
        return Ok(panels);
    }

    // Firstplatte: unten bis zr0, zwischen den Giebeln bis zb; oben ein schmaler Kamm und in der Mitte der Aufhänger
    let lp = dr;
    let zt = zr0 + t * ca + mx(0.8, 0.4 * t);
    let wk = mx(1.5, 0.7 * t);
    let mid = lp / 2.0;
    let mut pts: Vec<Pt> = vec![p(0.0, zr0), p(ov, zr0), p(ov, zb), p(ov + d, zb), p(ov + d, zr0), p(lp, zr0), p(lp, zt)];
    let (hole, shape_pts): (Vec<Pt>, Vec<Pt>);
    if oo.hanger == "arch" || oo.hanger == "point" {
        let rh = mx(1.5, mn(4.0, lp * 0.07));
        if oo.hanger == "arch" {
            let hh = 2.0 * rh + 2.0 * wk + 1.0;
            for i in 1..48 {
                let u = (PI * i as f64) / 48.0;
                pts.push(p(mid + mid * cos(u), zt + hh * sin(u)));
            }
            hole = circle(mid, zt + hh - wk - rh, rh, 32);
        } else {
            let hh = mx(lp * 0.35, 3.2 * (rh + wk));
            pts.push(p(mid, zt + hh));
            hole = circle(mid, zt + mx(rh + 0.5, hh * 0.32), rh, 32);
        }
        pts.push(p(0.0, zt));
        shape_pts = pts;
    } else {
        pts.push(p(0.0, zt));
        let (shape, hx, hy) = hanger_raw(&oo.hanger)?;
        let fr = free_radius(&shape, hx, hy);
        let s = mx(mx(10.0, mn(40.0, lp * 0.55)), (1.5 + wk) / fr);
        let by = zt - 0.12 * s;
        shape_pts = unite(&[pts, shape.iter().map(|q| p(mid + q.x * s, by + q.y * s)).collect()])?;
        hole = circle(mid + hx * s, by + hy * s, fr * s - wk, 32);
    }
    let top_z = max_of(&shape_pts, |q| q.y);
    panels.push(panel(
        "hanger",
        lp,
        top_z - zb,
        shape_pts.iter().map(|q| p(q.x, q.y - zb)).collect(),
        Some(vec![hole.iter().map(|q| p(q.x, q.y - zb)).collect()]),
        Some(Place { o: [w / 2.0 + t / 2.0, -ov, zb], u: [0.0, 1.0, 0.0], v: [0.0, 0.0, 1.0], n: [-1.0, 0.0, 0.0] }),
    ));
    Ok(panels)
}

/// Lage des Einfluglochs für die Anzeige (Unterkante über dem Boden innen), für beide Arten
pub fn hole_floor(o: &BirdhouseOptions) -> Result<f64, String> {
    Ok(if is_orn(o) { orn_spot(o)?.floor } else { hole_spot(o).floor })
}

/// Alles, was das Fenster vom Vogelhaus braucht: Platten, Größe, Problem, Höhe des Einfluglochs
pub fn birdhouse(o: &BirdhouseOptions) -> Result<Value, String> {
    let problem = bird_problem(o);
    Ok(json!({ "problem": problem, "panels": birdhouse_panels(o)?, "size": birdhouse_size(o)?, "floor": hole_floor(o)? }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use std::io::Read;

    #[test]
    fn no_corner_hangs_on_a_point() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("birdhouse-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let key = |q: &Pt| ((q.x * 1e6).round() as i64, (q.y * 1e6).round() as i64);
        let mut bad = vec![];
        for c in &cases {
            let o: BirdhouseOptions = serde_json::from_value(c["o"].clone()).unwrap();
            for pn in raw_bird(&o).unwrap_or_default().into_iter().filter(|pn| ["front", "back", "left", "right", "bottom"].contains(&pn.name.as_str())) {
                let mut seen = std::collections::HashSet::new();
                if let Some(q) = pn.pts.iter().find(|q| !seen.insert(key(q))) {
                    bad.push(format!("{}: {} at ({:.2}, {:.2})", c["name"], pn.name, q.x, q.y));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn walls_fit_together() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("birdhouse-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        let mut checked = 0;
        for c in &cases {
            let o: BirdhouseOptions = serde_json::from_value(c["o"].clone()).unwrap();
            if o.door || (is_orn(&o) && orn_opts(&o).base != "none") {
                continue;
            }
            let Ok(panels) = raw_bird(&o) else { continue };
            let dm = bird_dims(&o, false);
            let ps: Vec<_> = panels.into_iter().filter(|pn| ["front", "back", "left", "right", "bottom"].contains(&pn.name.as_str())).map(|pn| (pn.pts, pn.at.unwrap())).collect();
            assert_eq!(ps.len(), 5, "{}", c["name"]);
            let (twice, empty) = crate::boxgen::tests::shell_check(&ps, dm.t, dm.w, dm.d, dm.hs, false, 1.0);
            assert!(twice.is_empty() && empty.is_empty(), "{}: {} doppelt (z. B. {:?}), {} leer (z. B. {:?})", c["name"], twice.len(), twice.first(), empty.len(), empty.first());
            checked += 1;
        }
        assert!(checked >= 5, "only {checked}");
    }

    #[test]
    fn same_birdhouses_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("birdhouse-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 40);
        for c in &cases {
            let o: BirdhouseOptions = serde_json::from_value(c["o"].clone()).unwrap();
            let got = birdhouse(&o).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
        }
        println!("{} birdhouses the same as birdhouse.ts", cases.len());
    }
}
