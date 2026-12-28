//! SCHICHT-ANHÄNGER – 2 bis 5 gleich große Schichten aus Sperrholz, aufeinander geleimt, ergeben einen Anhänger mit Tiefe:
//! hinten die volle Grundplatte mit Himmel (Mond und Sterne graviert oder ausgeschnitten, auf Wunsch ein Name), davor
//! Schichten mit einem Fenster und einer Landschaft (vorn groß und tief, hinten klein und höher – je weiter hinten, desto
//! feiner), ganz vorn ein Rahmen mit Zierrand. Jede Schicht hat denselben Umriss und dasselbe Aufhängeloch: Stab oder
//! Bohrer durchs Loch stecken, dann liegen alle Schichten genau übereinander. Auf Wunsch zwei kleine Passlöcher im Rahmen
//! (alle Schichten außer der vorderen) für Zahnstocher beim Leimen.
//!
//! Die Fenster werden je Schicht nach hinten um „Stufe“ kleiner – so sieht man am Rand jede Schicht als Stufe.
//! Umrisse, Landschaften und Motive kommen aus ornament.rs, landscape.rs und shadowbox.rs (alles eigene Formen).
//! Die Schrift kommt fertig gelesen aus dem Fenster. Ergebnis von hinten (0) nach vorn (n − 1).

use crate::gcodesim::{hypot2, mn, mx};
use crate::jsmath::js_round;
use crate::landscape::{Rng, SceneOptions};
use crate::layerscene::layer_scene;
use crate::nameconnect::{bounds, clip_lines, grow, in_region, outline_lines, union, Bounds, ScoreLine, XY};
use crate::ornament::{biggest, fit_text, hole_margin, motif, ornament_body, OrnamentOptions, OrnamentText};
use crate::polyclip::{self, Multi, Op};
use crate::shadowbox::{fill_close_holes, theme_sky};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f64::consts::PI;

/// so viele Schichten höchstens
pub const MAX_LAYERS: usize = 5;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LayerOrnOptions {
    pub theme: String,
    pub shape: String,
    /// Höhe des Körpers in mm (ohne Aufsatz und Ring)
    pub size: f64,
    /// Zacken beim Stern
    pub points: f64,
    pub topper: String,
    /// "hole" oder "ring"
    pub hanger: String,
    pub hole_d: f64,
    /// Anzahl der Schichten 2 … 5
    pub layers: f64,
    /// Materialdicke (für die 3D-Ansicht und die Gesamtdicke)
    pub t: f64,
    /// Breite des vorderen Rahmens
    pub frame: f64,
    /// um so viel wird das Fenster je Schicht nach hinten kleiner
    pub step: f64,
    pub scene: String,
    pub seed: f64,
    /// Himmel auf der Grundplatte: "engrave", "cut", "none"
    pub sky: String,
    /// Zierrand vorn: "stars", "hearts", "dots", "line", "none"
    pub rim: String,
    /// Passlöcher für Zahnstocher
    pub pins: bool,
    pub pin_d: f64,
    /// sichtbare Flächen gravieren: "scenes" (Landschaft und Stufen der mittleren Schichten), "all" (dazu der Himmel der
    /// Grundplatte – Sterne und Mond bleiben hell: hell auf dunkel), "edges" (nur ein Band entlang der Kanten), "none"
    pub fill: String,
    /// Name: "back" (graviert auf der Grundplatte), "banner" (graviert auf einem Band vorn), "cut" (Buchstaben vorn
    /// stehen auf einem Steg im Fenster)
    pub name_at: String,
    /// eigener Umriss (Form "custom", aus der Zeichnung)
    #[serde(skip)]
    pub custom: Multi,
    /// eigene Silhouette (Landschaft "own", aus der Zeichnung)
    #[serde(skip)]
    pub own: Multi,
}

impl Default for LayerOrnOptions {
    fn default() -> Self {
        LayerOrnOptions {
            theme: "christmas".into(),
            shape: "ball".into(),
            size: 80.0,
            points: 5.0,
            topper: "none".into(),
            hanger: "hole".into(),
            hole_d: 4.0,
            layers: 4.0,
            t: 3.0,
            frame: 5.0,
            step: 1.5,
            scene: "village".into(),
            seed: 1.0,
            sky: "engrave".into(),
            rim: "stars".into(),
            pins: false,
            pin_d: 1.5,
            fill: "scenes".into(),
            name_at: "back".into(),
            custom: Vec::new(),
            own: Vec::new(),
        }
    }
}

// ---------- kleine Helfer ----------

fn poly(r: &[XY]) -> Multi {
    let mut v = r.to_vec();
    if let Some(&f) = r.first() {
        v.push(f);
    }
    vec![vec![v]]
}

fn disk(c: XY, r: f64) -> Multi {
    let n = mx(24.0, mn(96.0, (r * 8.0).ceil())) as usize;
    poly(&(0..n).map(|i| {
        let a = i as f64 / n as f64 * PI * 2.0;
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    }).collect::<Vec<_>>())
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    poly(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(a);
    }
    polyclip::run(Op::Difference, &[a, b.clone()])
}

fn inter(a: Multi, b: &Multi) -> Result<Multi, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(Vec::new());
    }
    polyclip::run(Op::Intersection, &[a, b.clone()])
}

/// Fläche um d nach innen (wie inset_area in ornament.rs)
fn inset(m: &Multi, d: f64) -> Result<Multi, String> {
    let b = bounds(m);
    let around = diff(rect(b.x0 - 5.0, b.y0 - 5.0, b.x1 + 5.0, b.y1 + 5.0), m)?;
    diff(m.clone(), &grow(&around, d, true))
}

/// liegt `a` ganz in `inside`?
fn within(a: &Multi, inside: &Multi) -> Result<bool, String> {
    Ok(diff(a.clone(), inside)?.iter().all(|p| p.first().is_none_or(|r| ring_area(r) < 1e-3)))
}

fn ring_area(r: &[XY]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (r[i], r[(i + 1) % n]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    (a / 2.0).abs()
}

fn empty(b: &Bounds) -> bool {
    !(b.x1 > b.x0 && b.y1 > b.y0)
}

/// halbe Breite von `m` auf Höhe y um x = 0 (beide Seiten frei), in 0,5-mm-Schritten
fn half_width(m: &Multi, y: f64, limit: f64) -> f64 {
    let mut w = 0.0;
    while w < limit && in_region(m, w + 0.5, y) && in_region(m, -w - 0.5, y) {
        w += 0.5;
    }
    w
}

/// Punkte im gleichen Abstand entlang eines geschlossenen Rings, Anfang am tiefsten Punkt (dann spiegelgleich)
fn along(ring: &[XY], count: usize) -> Vec<XY> {
    let n = ring.len();
    if n < 3 || count == 0 {
        return Vec::new();
    }
    let start = (0..n).min_by(|&a, &b| (ring[a][1], ring[a][0].abs()).partial_cmp(&(ring[b][1], ring[b][0].abs())).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
    let pts: Vec<XY> = (0..=n).map(|i| ring[(start + i) % n]).collect();
    let total: f64 = pts.windows(2).map(|w| hypot2(w[1][0] - w[0][0], w[1][1] - w[0][1])).sum();
    if !(total > 0.0) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    let (mut seg, mut done) = (0usize, 0.0);
    for k in 0..count {
        let want = total * k as f64 / count as f64;
        while seg + 1 < pts.len() - 1 && done + hypot2(pts[seg + 1][0] - pts[seg][0], pts[seg + 1][1] - pts[seg][1]) < want {
            done += hypot2(pts[seg + 1][0] - pts[seg][0], pts[seg + 1][1] - pts[seg][1]);
            seg += 1;
        }
        let (a, b) = (pts[seg], pts[seg + 1]);
        let l = hypot2(b[0] - a[0], b[1] - a[1]);
        let f = if l > 0.0 { ((want - done) / l).clamp(0.0, 1.0) } else { 0.0 };
        out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
    }
    out
}

/// rechte Hälfte (von oben Mitte im Uhrzeigersinn nach unten Mitte) gespiegelt zu einem Ring
fn mirrored(right: &[XY]) -> Vec<XY> {
    let mut v = right.to_vec();
    v.extend(right[1..right.len() - 1].iter().rev().map(|q| [-q[0], q[1]]));
    v
}

/// Formen nur dieses Anhängers (Einheiten, unten bei y = 0): Haus, Laterne, Schneekugel
pub fn own_outline(shape: &str) -> Option<Multi> {
    match shape {
        "house" => Some(poly(&mirrored(&[[0.0, 1.0], [0.52, 0.6], [0.43, 0.6], [0.43, 0.0], [0.0, 0.0]]))),
        "lantern" => Some(poly(&mirrored(&[
            [0.0, 1.0],
            [0.09, 0.97],
            [0.09, 0.92],
            [0.3, 0.84],
            [0.37, 0.78],
            [0.3, 0.74],
            [0.3, 0.16],
            [0.37, 0.1],
            [0.37, 0.0],
            [0.0, 0.0],
        ]))),
        "globe" => union(&[disk([0.0, 0.57], 0.43), poly(&[[-0.37, 0.0], [0.37, 0.0], [0.3, 0.2], [-0.3, 0.2]])]).ok(),
        _ => None,
    }
}

/// eigene Silhouette in die Landschaft: höchstens 75 % der Fensterbreite und 55 % seiner Höhe, mittig, unten im Boden
fn fit_own(own: &Multi, wb: &Bounds, wh: f64, ground: f64) -> Multi {
    let b = bounds(own);
    if empty(&b) {
        return Vec::new();
    }
    let k = mn((wb.x1 - wb.x0) * 0.75 / (b.x1 - b.x0), wh * 0.55 / (b.y1 - b.y0));
    let cx = (b.x0 + b.x1) / 2.0;
    own.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [(q[0] - cx) * k, ground + (q[1] - b.y0) * k]).collect()).collect()).collect()
}

/// größtes Stück behalten, die übrigen zählen
fn keep_biggest(m: Multi, dropped: &mut usize) -> Multi {
    let m: Multi = m.into_iter().filter(|p| p.first().is_some_and(|r| ring_area(r) > 0.01)).collect();
    if m.len() > 1 {
        *dropped += m.len() - 1;
        biggest(&m)
    } else {
        m
    }
}

/// fertiger Schicht-Anhänger: {layers, engrave, lines (je Schicht, hinten zuerst), w, h, n, t, frame, deepest, pins,
/// textFit, dropped}
pub fn layer_ornament(o: &LayerOrnOptions, text: &OrnamentText) -> Result<Value, String> {
    let n = js_round(mx(2.0, mn(MAX_LAYERS as f64, if o.layers.is_nan() { 4.0 } else { o.layers }))) as usize;
    let size = mx(30.0, if o.size.is_nan() { 80.0 } else { o.size });
    let fw = mx(1.0, mn(if o.frame.is_nan() { 5.0 } else { o.frame }, size / 5.0));
    let step = mx(0.0, mn(if o.step.is_nan() { 0.0 } else { o.step }, size / 10.0));
    let t = mx(0.5, if o.t.is_nan() { 3.0 } else { o.t });
    // eigener Umriss: aus der Zeichnung ("custom") oder Haus, Laterne, Schneekugel; fehlt die Zeichnung, eine Kugel
    let custom_missing = o.shape == "custom" && o.custom.is_empty();
    let custom_area = if o.shape == "custom" { (!o.custom.is_empty()).then(|| o.custom.clone()) } else { own_outline(&o.shape) };
    let base = OrnamentOptions {
        shape: if custom_area.is_some() || custom_missing { "ball".into() } else { o.shape.clone() },
        custom_area,
        size,
        points: o.points,
        hanger: if o.hanger == "ring" { "ring".into() } else { "hole".into() },
        hole_d: mx(1.0, o.hole_d),
        inner: "engrave".into(),
        text_size: 100.0,
        deco: "none".into(),
        topper: Some(if o.topper.is_empty() { "none".into() } else { o.topper.clone() }),
        ..Default::default()
    };
    let ob = ornament_body(&base)?;
    let plain = ornament_body(&OrnamentOptions { hanger: "none".into(), topper: Some("none".into()), ..base.clone() })?.body;
    // Umriss mit Aufhängeloch: in jeder Schicht gleich, so liegen sie beim Leimen genau übereinander
    let outline = diff(ob.body.clone(), &ob.hole)?;
    let ob_b = bounds(&outline);
    let keep_out = ob.hole_at.map(|at| disk(at, ob.hole_r + hole_margin(ob.hole_r) + fw * 0.5));

    // Fenster je Schicht (0 = vorne): nach hinten um `step` kleiner
    let mut wins: Vec<Multi> = Vec::with_capacity(n - 1);
    for j in 0..n - 1 {
        let mut w = inset(&plain, fw + j as f64 * step)?;
        if let Some(k) = &keep_out {
            w = diff(w, k)?;
        }
        wins.push(w);
    }
    let wb0 = bounds(&wins[0]);
    if empty(&wb0) {
        return Err("layerOrn: frame too wide".into());
    }
    let wh0 = wb0.y1 - wb0.y0;

    // Passlöcher: links und rechts in der Mitte des vorderen Rahmens, auf Höhe der Fenstermitte
    let mut pins: Multi = Vec::new();
    let pin_r = mx(0.5, o.pin_d / 2.0);
    if o.pins && fw >= 2.0 * pin_r + 2.0 {
        let yc = (wb0.y0 + wb0.y1) / 2.0;
        let edge = half_width(&plain, yc, size * 2.0);
        if edge > fw {
            let x = edge - fw / 2.0;
            pins = union(&[disk([-x, yc], pin_r), disk([x, yc], pin_r)])?;
        }
    }

    // Landschaft: bei 3+ Schichten auf den mittleren (vorderste = nah, hinterste = fern), bei 2 auf der vorderen
    let scene_js: Vec<usize> = if n >= 3 { (1..n - 1).collect() } else { vec![0] };
    let kind = if o.scene.is_empty() { "none".to_string() } else { o.scene.clone() };
    let seed = if o.seed == 0.0 || o.seed.is_nan() { 1.0 } else { o.seed };
    let mut rng = Rng::new(seed);
    let mut dropped = 0usize;
    let mut land_top = f64::NEG_INFINITY;
    // Schichten von vorne (j = 0) nach hinten (j = n − 2), die Grundplatte kommt danach
    let mut fronts: Vec<Multi> = Vec::with_capacity(n - 1);
    for (j, win) in wins.iter().enumerate() {
        let fr = fw + j as f64 * step;
        let mut layer = diff(outline.clone(), win)?;
        if let Some(q) = scene_js.iter().position(|&s| s == j).filter(|_| kind != "none") {
            let m = scene_js.len();
            let k = if m > 1 { q as f64 / (m - 1) as f64 } else { 0.0 };
            let wb = bounds(win);
            let land_seed = (rng.next() * 1e6).floor() + 1.0;
            if !empty(&wb) {
                let wh = wb.y1 - wb.y0;
                // eigene Silhouette: vorderste Landschafts-Schicht, alle übrigen nur Hügel
                let own_here = kind == "own";
                let (ground, hill) = (mx(wb0.y0 + wh0 * (0.06 + 0.26 * k), wb.y0 + wh * 0.05), wh0 * (0.035 + 0.03 * k));
                let mut land = layer_scene(&SceneOptions {
                    x0: wb.x0 - 2.0,
                    x1: wb.x1 + 2.0,
                    bottom: wb.y0 - fr,
                    base: ground,
                    hill,
                    item: wh0 * (0.30 - 0.13 * k),
                    kind: if own_here { "hills".into() } else { kind.clone() },
                    seed: land_seed,
                    houses: Some(0.3 + 0.3 * k),
                })?
                .0;
                if own_here && q == 0 && !o.own.is_empty() {
                    let mine = fit_own(&o.own, &wb, wh, ground - hill - 0.5);
                    if !mine.is_empty() {
                        land = union(&[land, mine])?;
                    }
                }
                let reach = inset(&plain, fr / 2.0)?;
                let land_in = inter(land, &reach)?;
                if !land_in.is_empty() {
                    land_top = land_top.max(bounds(&inter(land_in.clone(), win)?).y1);
                    layer = union(&[layer, land_in])?;
                }
            }
        }
        layer = fill_close_holes(keep_biggest(diff(layer, &ob.hole)?, &mut dropped));
        // Passlöcher erst nach dem Aufräumen – fill_close_holes würde so kleine Löcher wieder füllen
        if j > 0 {
            layer = diff(layer, &pins)?;
        }
        fronts.push(layer);
    }

    // Name vorn: graviert auf einem Band oder als Buchstaben auf einem Steg (beide reichen bis in den Rahmen)
    let mut text_fit = text.area.is_empty() && text.lines.is_empty();
    let name_front = !text_fit && (o.name_at == "banner" || o.name_at == "cut");
    let mut name_eng: Multi = Vec::new();
    let mut name_lines: Vec<ScoreLine> = Vec::new();
    if name_front {
        let reach = inset(&plain, fw / 2.0)?;
        let (yc, bh) = (wb0.y0 + wh0 * 0.2, wh0 * 0.2);
        let lim = wb0.x1 - wb0.x0;
        let tw = mn(half_width(&wins[0], yc - bh / 2.0, lim), half_width(&wins[0], yc + bh / 2.0, lim)) * 0.9;
        if tw > 4.0 {
            if o.name_at == "banner" {
                let tx = fit_text(text, Bounds { x0: -tw, y0: yc - bh * 0.32, x1: tw, y1: yc + bh * 0.32 }, 100.0);
                if !tx.area.is_empty() || !tx.lines.is_empty() {
                    let band = inter(rect(wb0.x0 - fw, yc - bh / 2.0, wb0.x1 + fw, yc + bh / 2.0), &reach)?;
                    fronts[0] = union(&[fronts[0].clone(), band])?;
                    name_eng = tx.area;
                    name_lines = tx.lines;
                    text_fit = true;
                }
            } else if !text.area.is_empty() {
                let only = OrnamentText { area: text.area.clone(), lines: Vec::new() };
                let tx = fit_text(&only, Bounds { x0: -tw, y0: yc - bh / 2.0, x1: tw, y1: yc + bh / 2.0 }, 100.0);
                if !tx.area.is_empty() {
                    let tb = bounds(&tx.area);
                    let bar_h = mx(2.0, (tb.y1 - tb.y0) * 0.25);
                    let bar = inter(rect(wb0.x0 - fw, tb.y0 - bar_h * 0.3, wb0.x1 + fw, tb.y0 + bar_h * 0.7), &reach)?;
                    let joined = union(&[fronts[0].clone(), bar, tx.area])?;
                    fronts[0] = fill_close_holes(keep_biggest(diff(joined, &ob.hole)?, &mut dropped));
                    text_fit = true;
                }
            }
        }
    }

    // Zierrand auf dem vorderen Rahmen
    let front = fronts[0].clone();
    let mut front_engrave: Multi = Vec::new();
    let mut front_lines: Vec<ScoreLine> = Vec::new();
    let mid = inset(&plain, fw / 2.0)?;
    match o.rim.as_str() {
        "line" => front_lines = clip_lines(&outline_lines(&mid), &front, 0.2),
        "stars" | "hearts" | "dots" => {
            let s = fw * if o.rim == "dots" { 0.9 } else { 0.62 };
            let kind = match o.rim.as_str() {
                "stars" => "stars",
                "hearts" => "hearts",
                _ => "dots",
            };
            if let Some(ring) = mid.iter().filter_map(|p| p.first()).max_by(|a, b| ring_area(a).total_cmp(&ring_area(b))) {
                let len: f64 = (0..ring.len()).map(|i| {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    hypot2(b[0] - a[0], b[1] - a[1])
                }).sum();
                let count = (len / (s * 1.9)).floor() as usize;
                let mut list: Vec<Multi> = Vec::new();
                for p in along(ring, count) {
                    if let Some(at) = ob.hole_at {
                        if hypot2(p[0] - at[0], p[1] - at[1]) < ob.hole_r + hole_margin(ob.hole_r) + s {
                            continue;
                        }
                    }
                    let m = motif(kind, p[0], p[1], s);
                    if within(&m, &front)? {
                        list.push(m);
                    }
                }
                if !list.is_empty() {
                    front_engrave = union(&list)?;
                }
            }
        }
        _ => {}
    }

    // Grundplatte mit Himmel im Fenster der hintersten Schicht
    let mut back = diff(outline.clone(), &pins)?;
    let deep = wins.last().cloned().unwrap_or_default();
    let wbd = bounds(&deep);
    let mut back_engrave: Multi = Vec::new();
    let mut back_lines: Vec<ScoreLine> = Vec::new();
    if !empty(&wbd) {
        let whd = wbd.y1 - wbd.y0;
        let (motifs, body) = theme_sky(if o.theme.is_empty() { "christmas" } else { &o.theme });
        let moon_r = whd * if body == "crescent" { 0.075 } else { 0.085 };
        let (mxx, my) = (wbd.x1 - (wbd.x1 - wbd.x0) * 0.27, wbd.y1 - whd * 0.2);
        let sky_on = o.sky == "engrave" || o.sky == "cut";
        // Platz für den Namen: über der Landschaft, unter dem Mond
        let mut text_box: Option<[f64; 4]> = None;
        if !text_fit && !name_front {
            let y0 = mx(wbd.y0 + whd * 0.4, if land_top.is_finite() { land_top + mx(1.5, whd * 0.03) } else { f64::NEG_INFINITY });
            let y_top = if sky_on { my - moon_r - whd * 0.03 } else { wbd.y1 - whd * 0.08 };
            let mut y1 = mn(y_top, y0 + whd * 0.28);
            while y1 > y0 + whd * 0.1 && half_width(&deep, y1, wbd.x1) < half_width(&deep, y0, wbd.x1) * 0.6 {
                y1 -= whd * 0.02;
            }
            let hw = mn(mn(half_width(&deep, y0, wbd.x1), half_width(&deep, (y0 + y1) / 2.0, wbd.x1)), half_width(&deep, y1, wbd.x1)) * 0.86;
            if y1 - y0 > whd * 0.08 && hw > 3.0 {
                let tx = fit_text(text, Bounds { x0: -hw, y0, x1: hw, y1 }, 100.0);
                if !tx.area.is_empty() || !tx.lines.is_empty() {
                    let tb = bounds(&tx.area);
                    text_box = Some(if empty(&tb) { [-hw, y0, hw, y1] } else { [tb.x0, tb.y0, tb.x1, tb.y1] });
                    back_engrave = tx.area.clone();
                    back_lines = tx.lines.clone();
                    text_fit = true;
                }
            }
        }
        if sky_on {
            let full = disk([mxx, my], moon_r);
            let moon = if body == "crescent" { diff(full, &disk([mxx + moon_r * 0.45, my + moon_r * 0.25], moon_r * 0.9))? } else if body == "sun" { union(&[full, motif("suns", mxx, my, moon_r * 2.6)])? } else { full };
            let mut parts: Vec<Multi> = vec![moon];
            let free = inset(&deep, mx(1.5, whd * 0.03))?;
            let mut r = Rng::new(seed * 7.0 + 3.0);
            let y_low = mx(wbd.y0 + whd * 0.45, if land_top.is_finite() { land_top + 1.0 } else { f64::NEG_INFINITY });
            let mut tries = 0;
            while tries < 60 && parts.len() < 12 {
                tries += 1;
                let x = wbd.x0 + (wbd.x1 - wbd.x0) * (0.06 + r.next() * 0.88);
                let y = y_low + (wbd.y1 - y_low) * r.next();
                let s = whd * (0.045 + r.next() * 0.04);
                let mi = ((r.next() * motifs.len() as f64).floor() as usize) % motifs.len();
                if hypot2(x - mxx, y - my) < moon_r * if body == "sun" { 1.5 } else { 1.1 } + s {
                    continue;
                }
                if let Some(b) = text_box {
                    if x + s > b[0] - 1.0 && x - s < b[2] + 1.0 && y + s > b[1] - 1.0 && y - s < b[3] + 1.0 {
                        continue;
                    }
                }
                if parts[1..].iter().any(|p| {
                    let b = bounds(p);
                    hypot2((b.x0 + b.x1) / 2.0 - x, (b.y0 + b.y1) / 2.0 - y) < s * 1.4
                }) {
                    continue;
                }
                let star = motif(motifs[mi], x, y, s * if motifs[0] == "stars" { 1.0 } else { 1.3 });
                if within(&star, &free)? {
                    parts.push(star);
                }
            }
            let sky = union(&parts)?;
            if o.sky == "cut" {
                back = diff(back, &sky)?;
            } else {
                back_engrave = union(&[back_engrave, sky])?;
            }
        }
    }
    back = keep_biggest(back, &mut dropped);
    back_lines = clip_lines(&back_lines, &back, 0.2);

    // sichtbare Flächen gravieren: was keine Schicht davor verdeckt (Stufen und Landschaft), vorn nur die Landschaft
    // im Fenster; 0,3 mm Abstand zu den Schnittkanten
    let mut fill_eng: Vec<Multi> = vec![Vec::new(); n - 1];
    if o.fill == "scenes" || o.fill == "all" || o.fill == "edges" {
        let band = mx(0.8, size * 0.015);
        for j in 0..n - 1 {
            let vis = if j == 0 {
                if !(scene_js.contains(&0) && kind != "none") {
                    continue;
                }
                inter(fronts[0].clone(), &wins[0])?
            } else {
                diff(fronts[j].clone(), &union(&fronts[..j])?)?
            };
            let vis = inset(&vis, 0.3)?;
            fill_eng[j] = if o.fill == "edges" { diff(vis.clone(), &inset(&vis, band)?)? } else { vis };
        }
        // „alle“: der Himmel der Grundplatte wird graviert, Mond, Sterne und Name bleiben hell (hell auf dunkel)
        if o.fill == "all" {
            let vis = inset(&diff(back.clone(), &union(&fronts)?)?, 0.3)?;
            let keep = if back_engrave.is_empty() { Vec::new() } else { grow(&back_engrave, 0.5, true) };
            back_engrave = diff(vis, &keep)?;
        }
    }

    // hinten zuerst
    let mut layers: Vec<Multi> = vec![back];
    let mut engrave: Vec<Multi> = vec![back_engrave];
    let mut lines: Vec<Vec<ScoreLine>> = vec![back_lines];
    for j in (0..n - 1).rev() {
        layers.push(fronts[j].clone());
        let mut e: Vec<Multi> = vec![fill_eng[j].clone()];
        if j == 0 {
            e.push(front_engrave.clone());
            e.push(name_eng.clone());
        }
        e.retain(|m| !m.is_empty());
        engrave.push(if e.len() > 1 { union(&e)? } else { e.pop().unwrap_or_default() });
        let mut l = if j == 0 { front_lines.clone() } else { Vec::new() };
        if j == 0 {
            l.extend(clip_lines(&name_lines, &fronts[0], 0.2));
        }
        lines.push(l);
    }
    let deepest = if empty(&wbd) { 0.0 } else { wbd.y1 - wbd.y0 };
    Ok(json!({
        "layers": layers, "engrave": engrave, "lines": lines, "w": ob_b.x1 - ob_b.x0, "h": ob_b.y1 - ob_b.y0, "n": n, "t": t,
        "frame": fw, "step": step, "deepest": deepest, "pins": !pins.is_empty(), "textFit": text_fit, "dropped": dropped,
        "customMissing": custom_missing, "ownMissing": kind == "own" && o.own.is_empty(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(o: &LayerOrnOptions) -> Value {
        layer_ornament(o, &OrnamentText::default()).unwrap()
    }
    fn multi(v: &Value) -> Multi {
        serde_json::from_value(v.clone()).unwrap()
    }
    fn area(m: &Multi) -> f64 {
        m.iter().map(|p| p.iter().enumerate().map(|(i, r)| if i == 0 { ring_area(r) } else { -ring_area(r) }).sum::<f64>()).sum()
    }
    fn outer_area(m: &Multi) -> f64 {
        m.iter().filter_map(|p| p.first()).map(|r| ring_area(r)).sum()
    }

    #[test]
    fn default_has_four_layers_of_one_piece_with_the_same_outline() {
        let r = run(&LayerOrnOptions::default());
        let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
        assert_eq!(ls.len(), 4);
        assert_eq!(r["n"].as_u64(), Some(4));
        // every layer is one piece with the same outer outline (so they stack)
        let b0 = bounds(&ls[0]);
        for (i, l) in ls.iter().enumerate() {
            assert_eq!(l.len(), 1, "layer {i} has {} pieces", l.len());
            let b = bounds(l);
            for (p, q) in [(b.x0, b0.x0), (b.y0, b0.y0), (b.x1, b0.x1), (b.y1, b0.y1)] {
                assert!((p - q).abs() < 0.05, "layer {i}: {b:?} vs {b0:?}");
            }
            // the hanging hole goes through every layer: 80 mm ball, 4 mm hole near the top
            let at_hole = l[0][1..].iter().any(|h| {
                let hb = bounds(&vec![vec![h.clone()]]);
                (hb.x1 - hb.x0 - 4.0).abs() < 0.2 && (hb.x0 + hb.x1).abs() < 0.1
            });
            assert!(at_hole, "layer {i} without hanging hole");
        }
        // back plate is the fullest, the front frame the emptiest
        let a: Vec<f64> = ls.iter().map(area).collect();
        assert!(a[0] > a[1] && a[0] > a[3], "{a:?}");
        assert!(a[3] < a[2] && a[3] < a[1], "{a:?}");
        // ball 80 mm high, 5 mm frame: total 4 × 3 mm
        assert!((r["h"].as_f64().unwrap() - 80.0).abs() < 0.5);
        assert_eq!(r["t"].as_f64(), Some(3.0));
        assert_eq!(r["dropped"].as_u64(), Some(0));
    }

    #[test]
    fn windows_shrink_by_the_step_towards_the_back() {
        // ring hanger: the window top is not cut by the space around a hanging hole
        let o = LayerOrnOptions { scene: "none".into(), rim: "none".into(), sky: "none".into(), layers: 5.0, step: 2.0, hanger: "ring".into(), ..Default::default() };
        let r = run(&o);
        let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
        // window = biggest hole of each frame layer (1 = behind the back plate's neighbour … 4 = front)
        let win = |m: &Multi| m[0][1..].iter().map(|h| bounds(&vec![vec![h.clone()]])).max_by(|a, b| (a.y1 - a.y0).total_cmp(&(b.y1 - b.y0))).unwrap();
        let wins: Vec<Bounds> = ls[1..].iter().map(win).collect();
        let ws: Vec<f64> = wins.iter().map(|b| b.x1 - b.x0).collect();
        let hs: Vec<f64> = wins.iter().map(|b| b.y1 - b.y0).collect();
        // the ball is 74.6 mm wide: front window 74.6 − 2·5, each layer further back 2·2 mm narrower
        let ball_w = r["w"].as_f64().unwrap();
        assert!((ws[3] - (ball_w - 10.0)).abs() < 0.4, "{ws:?}");
        for k in 0..3 {
            assert!((ws[k + 1] - ws[k] - 4.0).abs() < 0.4, "{ws:?}");
            // in height at least the step on both sides (the small cap on top of the ball takes more)
            assert!(hs[k + 1] - hs[k] > 4.0 - 0.4, "{hs:?}");
        }
        assert!((hs[3] - 70.0).abs() < 0.6, "{hs:?}");
        assert!((r["deepest"].as_f64().unwrap() - hs[0]).abs() < 0.6);
        // no scene: back plate is the full outline minus the hanging hole
        assert!(outer_area(&ls[0]) - area(&ls[0]) < 4.0 * 4.0);
        assert_eq!(ls[0][0].len(), 2, "outline + hanging hole only");
    }

    #[test]
    fn scene_layers_get_finer_towards_the_back_and_stay_in_one_piece() {
        for seed in [1.0, 7.0, 42.0] {
            for kind in ["trees", "village", "gifts", "hills"] {
                let o = LayerOrnOptions { scene: kind.into(), seed, ..Default::default() };
                let r = run(&o);
                for (i, l) in r["layers"].as_array().unwrap().iter().enumerate() {
                    assert_eq!(multi(l).len(), 1, "{kind} seed {seed} layer {i}");
                }
            }
        }
        // middle layers carry more material than the bare front frame
        let r = run(&LayerOrnOptions::default());
        let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
        assert!(area(&ls[1]) > area(&ls[3]) + 50.0);
        assert!(area(&ls[2]) > area(&ls[3]) + 50.0);
    }

    #[test]
    fn rim_stars_sit_on_the_front_frame_and_sky_on_the_back() {
        let r = run(&LayerOrnOptions::default());
        let e: Vec<Multi> = r["engrave"].as_array().unwrap().iter().map(multi).collect();
        let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
        assert!(!e[0].is_empty(), "sky on the back plate");
        assert!(!e[3].is_empty(), "stars on the front frame");
        // middle layers: their visible steps and scenes are engraved (default "scenes")
        assert!(!e[1].is_empty() && !e[2].is_empty());
        assert!(within(&e[1], &ls[1]).unwrap() && within(&e[2], &ls[2]).unwrap());
        assert!(within(&e[3], &ls[3]).unwrap());
        assert!(within(&e[0], &ls[0]).unwrap());
        // stars are mirror-symmetric around x = 0 on a ball (start at the lowest point)
        let b = bounds(&e[3]);
        assert!((b.x0 + b.x1).abs() < 0.5, "{b:?}");
        // cut sky: holes in the back plate instead of engraving
        let c = run(&LayerOrnOptions { sky: "cut".into(), fill: "none".into(), ..Default::default() });
        let back = multi(&c["layers"][0]);
        assert!(back[0].len() > 2, "stars cut out");
        assert!(multi(&c["engrave"][0]).is_empty());
        // score line rim
        let l = run(&LayerOrnOptions { rim: "line".into(), ..Default::default() });
        assert!(!l["lines"][3].as_array().unwrap().is_empty());
    }

    #[test]
    fn pins_go_through_all_layers_but_the_front() {
        let r = run(&LayerOrnOptions { pins: true, pin_d: 1.5, scene: "none".into(), ..Default::default() });
        assert_eq!(r["pins"].as_bool(), Some(true));
        let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
        let small = |m: &Multi| m[0][1..].iter().filter(|h| {
            let b = bounds(&vec![vec![(*h).clone()]]);
            (b.x1 - b.x0 - 1.5).abs() < 0.15
        }).count();
        assert_eq!(small(&ls[0]), 2);
        assert_eq!(small(&ls[1]), 2);
        assert_eq!(small(&ls[2]), 2);
        assert_eq!(small(&ls[3]), 0);
        // frame too narrow for the pins: none
        let r = run(&LayerOrnOptions { pins: true, pin_d: 3.0, frame: 4.0, ..Default::default() });
        assert_eq!(r["pins"].as_bool(), Some(false));
    }

    #[test]
    fn every_theme_shape_and_layer_count_builds() {
        for shape in ["ball", "bell", "heart", "tree", "star", "arch", "egg", "pumpkin", "ghost", "flower", "sun", "leaf", "acorn", "clover", "drop", "cloud", "apple", "shield", "cat", "bear"] {
            for n in [2.0, 3.0, 5.0] {
                for hanger in ["hole", "ring"] {
                    let o = LayerOrnOptions { shape: shape.into(), layers: n, hanger: hanger.into(), ..Default::default() };
                    let r = layer_ornament(&o, &OrnamentText::default()).unwrap_or_else(|e| panic!("{shape} {n} {hanger}: {e}"));
                    let ls = r["layers"].as_array().unwrap();
                    assert_eq!(ls.len(), n as usize);
                    assert!(ls.iter().all(|l| !multi(l).is_empty()), "{shape} {n} {hanger}");
                }
            }
        }
        // values out of range are clamped
        let r = run(&LayerOrnOptions { layers: 9.0, size: 5.0, frame: 100.0, ..Default::default() });
        assert_eq!(r["n"].as_u64(), Some(5));
        assert!((r["frame"].as_f64().unwrap() - 6.0).abs() < 1e-9);
        // same seed, same result
        assert_eq!(run(&LayerOrnOptions::default()), run(&LayerOrnOptions::default()));
    }

    #[test]
    fn text_is_engraved_on_the_back_plate_above_the_scene() {
        // a 30 × 10 block stands in for a name
        let text = OrnamentText { area: rect(0.0, 0.0, 30.0, 10.0), lines: Vec::new() };
        let r = layer_ornament(&LayerOrnOptions::default(), &text).unwrap();
        assert_eq!(r["textFit"].as_bool(), Some(true));
        let e = multi(&r["engrave"][0]);
        let back = multi(&r["layers"][0]);
        assert!(within(&e, &back).unwrap());
        // the name block is in there, centred
        assert!(e.iter().any(|p| {
            let b = bounds(&vec![p.clone()]);
            (b.x0 + b.x1).abs() < 0.5 && ((b.x1 - b.x0) / (b.y1 - b.y0) - 3.0).abs() < 0.05
        }));
    }

    #[test]
    fn visible_parts_are_engraved_and_only_those() {
        let get = |fill: &str| {
            let r = run(&LayerOrnOptions { fill: fill.into(), ..Default::default() });
            let e: Vec<Multi> = r["engrave"].as_array().unwrap().iter().map(multi).collect();
            let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
            (e, ls)
        };
        let (none, _) = get("none");
        assert!(none[1].is_empty() && none[2].is_empty());
        let (sc, ls) = get("scenes");
        // what is engraved on a middle layer is not hidden by any layer in front of it
        for i in 1..3 {
            let front_of: Vec<Multi> = ls[i + 1..].to_vec();
            let cover = union(&front_of).unwrap();
            let hidden = inter(sc[i].clone(), &cover).unwrap();
            assert!(area(&hidden) < 0.5, "layer {i}: {} mm² hidden", area(&hidden));
            assert!(area(&sc[i]) > 30.0, "layer {i}");
        }
        // edges: a band, less than the whole surface
        let (ed, _) = get("edges");
        assert!(area(&ed[1]) > 5.0 && area(&ed[1]) < area(&sc[1]) * 0.9);
        // all: the sky gets engraved, the moon and stars stay light (much more area, but not over the motifs)
        let (al, als) = get("all");
        assert!(area(&al[0]) > area(&sc[0]) * 2.0, "{} vs {}", area(&al[0]), area(&sc[0]));
        assert!(area(&inter(al[0].clone(), &sc[0]).unwrap()) < 1.0);
        assert!(within(&al[0], &als[0]).unwrap());
    }

    #[test]
    fn name_on_a_banner_or_cut_out_in_front() {
        let text = OrnamentText { area: rect(0.0, 0.0, 30.0, 10.0), lines: Vec::new() };
        let plain = layer_ornament(&LayerOrnOptions::default(), &text).unwrap();
        let banner = layer_ornament(&LayerOrnOptions { name_at: "banner".into(), ..Default::default() }, &text).unwrap();
        assert_eq!(banner["textFit"].as_bool(), Some(true));
        let front = |r: &Value| multi(&r["layers"][3]);
        // the band adds material to the front, the name is engraved on it (not on the back)
        assert!(area(&front(&banner)) > area(&front(&plain)) + 100.0);
        assert!(within(&multi(&banner["engrave"][3]), &front(&banner)).unwrap());
        assert!(area(&multi(&banner["engrave"][0])) < area(&multi(&plain["engrave"][0])) - 50.0);
        assert_eq!(front(&banner).len(), 1);
        // cut: the letters stand on a bar in the window, still one piece with the frame
        let cut = layer_ornament(&LayerOrnOptions { name_at: "cut".into(), ..Default::default() }, &text).unwrap();
        assert_eq!(cut["textFit"].as_bool(), Some(true));
        assert_eq!(front(&cut).len(), 1);
        assert!(area(&front(&cut)) > area(&front(&plain)) + 100.0);
        // no text: nothing changes
        assert_eq!(run(&LayerOrnOptions { name_at: "cut".into(), ..Default::default() })["layers"], run(&LayerOrnOptions::default())["layers"]);
    }

    #[test]
    fn own_shapes_own_outline_and_own_silhouette() {
        for shape in ["house", "lantern", "globe"] {
            let r = run(&LayerOrnOptions { shape: shape.into(), ..Default::default() });
            let ls: Vec<Multi> = r["layers"].as_array().unwrap().iter().map(multi).collect();
            assert!(ls.iter().all(|l| l.len() == 1), "{shape}");
            assert!((r["h"].as_f64().unwrap() - 80.0).abs() < 1.0, "{shape}: {}", r["h"]);
        }
        // own outline from the drawing: a 60 × 50 rectangle becomes 80 mm high
        let custom = vec![vec![vec![[0.0, 0.0], [60.0, 0.0], [60.0, 50.0], [0.0, 50.0], [0.0, 0.0]]]];
        let r = run(&LayerOrnOptions { shape: "custom".into(), custom: custom.clone(), ..Default::default() });
        assert!((r["w"].as_f64().unwrap() - 96.0).abs() < 1.0, "{}", r["w"]);
        assert_eq!(r["customMissing"].as_bool(), Some(false));
        let m = run(&LayerOrnOptions { shape: "custom".into(), ..Default::default() });
        assert_eq!(m["customMissing"].as_bool(), Some(true));
        // own silhouette in the front-most scene layer, the others only hills
        let own = vec![vec![vec![[0.0, 0.0], [10.0, 0.0], [5.0, 20.0], [0.0, 0.0]]]];
        let with = run(&LayerOrnOptions { scene: "own".into(), own, ..Default::default() });
        let hills = run(&LayerOrnOptions { scene: "hills".into(), ..Default::default() });
        assert_eq!(with["ownMissing"].as_bool(), Some(false));
        let a = |r: &Value, i: usize| area(&multi(&r["layers"][i]));
        assert!(a(&with, 2) > a(&hills, 2) + 50.0, "{} vs {}", a(&with, 2), a(&hills, 2));
        assert_eq!(multi(&with["layers"][2]).len(), 1);
        assert_eq!(run(&LayerOrnOptions { scene: "own".into(), ..Default::default() })["ownMissing"].as_bool(), Some(true));
        // the new scenes work in the layers too
        for kind in crate::layerscene::KINDS {
            let r = run(&LayerOrnOptions { scene: kind.into(), ..Default::default() });
            assert!(r["layers"].as_array().unwrap().iter().all(|l| multi(l).len() == 1), "{kind}");
        }
    }
}
