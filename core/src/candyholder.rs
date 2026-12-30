//! PRALINEN-HALTER – Zwilling von `src/candyHolder.ts` (candyHolder in beiden Bauarten, candyFits, suggestSize).
//!
//! Schichten: Front mit Fenstern (und Haltesteg), Mittelschichten mit Taschen, Rückwand; die Taschen werden an der echten
//! Kontur dorthin gesetzt, wo die Wand am dicksten ist bzw. genug Platz für den Text bleibt. Faltstreifen: ein Streifen
//! aus Vorderseite, Biegezone, Boden, Biegezone, Rückseite, zum Zelt gefaltet, dazu zwei Seitenstege.
//! Formen aus ornament.rs, Biegezonen aus generators.rs (livingHinge). Folgt dem TypeScript Zeile für Zeile.
//! Nur Vergleich: was eingefügt wird, bestimmt weiter das Fenster (editor/candyHolderGen.ts).
//! Gemeinsame Fälle: `tests/fixtures/candyholder-cases.json.gz`.

use crate::gcodesim::{hypot2, mn, mx};
use crate::generators::{living_hinge, suggest_for_thickness, HingeOptions};
use crate::jsmath::{self, js_round};
use crate::nameconnect::{bounds, clip_lines, grow, in_region, outline_lines, union, Bounds, ScoreLine, XY};
use crate::ornament::{decorate, exact_diff, fit_text, ornament_body, OrnamentOptions, OrnamentText};
use crate::polyclip::{self, v8_sort, Multi, Op};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Map, Value};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

const CANDY_MAX_MIDDLE: f64 = 30.0;
const ROUTER_R: f64 = 1.6;

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CandyOptions {
    pub build: String,
    #[serde(deserialize_with = "nan_num")]
    pub band_len: f64,
    pub shape: String,
    #[serde(deserialize_with = "nan_num")]
    pub points: f64,
    pub topper: String,
    pub deco: String,
    #[serde(deserialize_with = "nan_num")]
    pub size: f64,
    #[serde(deserialize_with = "nan_num")]
    pub thickness: f64,
    pub fill: String,
    #[serde(deserialize_with = "nan_num")]
    pub diameter: f64,
    #[serde(deserialize_with = "nan_num")]
    pub fill_w: f64,
    #[serde(deserialize_with = "nan_num")]
    pub fill_h: f64,
    #[serde(deserialize_with = "nan_num")]
    pub depth: f64,
    #[serde(deserialize_with = "nan_num")]
    pub clearance: f64,
    #[serde(deserialize_with = "nan_num")]
    pub count: f64,
    pub bar: bool,
    #[serde(deserialize_with = "nan_num")]
    pub bar_h: f64,
    pub hanger: String,
    #[serde(deserialize_with = "nan_num")]
    pub hole_d: f64,
    pub inner: String,
    #[serde(deserialize_with = "nan_num")]
    pub text_size: f64,
    pub router: bool,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: CandyOptions,
    pub text: OrnamentText,
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    mn(hi, mx(lo, v))
}
fn f1(v: f64) -> f64 {
    js_round(v * 10.0) / 10.0
}

/// Anzahl Mittelschichten: Fülltiefe + Spiel, auf ganze Schichten aufgerundet
fn middle_layers(depth: f64, clearance: f64, thickness: f64) -> f64 {
    mx(1.0, ((depth + clearance) / thickness - 1e-9).ceil())
}
fn min_wall(t: f64) -> f64 {
    2.0 * t
}
/// Fenstergröße in der Front (Füllung + Spiel)
fn window_size(o: &CandyOptions) -> (f64, f64) {
    if o.fill == "round" {
        (o.diameter + o.clearance, o.diameter + o.clearance)
    } else {
        (o.fill_w + o.clearance, o.fill_h + o.clearance)
    }
}
fn safe_corner_r(c: f64) -> f64 {
    c * (1.0 + FRAC_1_SQRT_2)
}
fn corner_r(o: &CandyOptions) -> f64 {
    if o.router {
        ROUTER_R
    } else {
        mn(1.5, safe_corner_r(o.clearance))
    }
}

// ---------- Abstände ----------

#[derive(Clone, Copy, Debug)]
struct Cell {
    cx: f64,
    cy: f64,
    hw: f64,
    hh: f64,
    r: f64,
}
fn cell_json(c: &Cell) -> Value {
    json!({ "cx": c.cx, "cy": c.cy, "hw": c.hw, "hh": c.hh, "r": c.r })
}
type Seg = [XY; 2];

/// Abstand zweier Strecken (0, wenn sie sich kreuzen)
fn seg_seg(a: XY, b: XY, c: XY, d: XY) -> f64 {
    let cr = |p: XY, q: XY, s: XY| (q[0] - p[0]) * (s[1] - p[1]) - (q[1] - p[1]) * (s[0] - p[0]);
    let (d1, d2, d3, d4) = (cr(a, b, c), cr(a, b, d), cr(c, d, a), cr(c, d, b));
    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) {
        return 0.0;
    }
    let pt = |p: XY, q: XY, s: XY| {
        let (vx, vy) = (s[0] - q[0], s[1] - q[1]);
        let l = vx * vx + vy * vy;
        let u = if l > 0.0 { clamp(((p[0] - q[0]) * vx + (p[1] - q[1]) * vy) / l, 0.0, 1.0) } else { 0.0 };
        hypot2(p[0] - q[0] - u * vx, p[1] - q[1] - u * vy)
    };
    mn(mn(mn(pt(a, c, d), pt(b, c, d)), pt(c, a, b)), pt(d, a, b))
}

/// Abstand einer Strecke zum Rand einer Öffnung; negativ, wenn sie hineinragt
fn cell_seg_gap(cell: &Cell, a: XY, b: XY) -> f64 {
    let (kx, ky) = (cell.hw - cell.r, cell.hh - cell.r);
    let in_core = |p: XY| (p[0] - cell.cx).abs() <= kx && (p[1] - cell.cy).abs() <= ky;
    if in_core(a) || in_core(b) {
        return -cell.r;
    }
    let (x0, x1, y0, y1) = (cell.cx - kx, cell.cx + kx, cell.cy - ky, cell.cy + ky);
    mn(mn(mn(seg_seg(a, b, [x0, y0], [x1, y0]), seg_seg(a, b, [x1, y0], [x1, y1])), seg_seg(a, b, [x1, y1], [x0, y1])), seg_seg(a, b, [x0, y1], [x0, y0])) - cell.r
}

fn segments(m: &Multi) -> Vec<Seg> {
    let mut out = Vec::new();
    for p in m {
        for r in p {
            let n = r.len();
            let mut j = n.wrapping_sub(1);
            for i in 0..n {
                if r[i][0] != r[j][0] || r[i][1] != r[j][1] {
                    out.push([r[j], r[i]]);
                }
                j = i;
            }
        }
    }
    out
}

/// Kleinster Abstand der Öffnungen zur Kontur; negativ = ragt hinaus oder liegt außerhalb
fn edge_gap(outline: &Multi, cells: &[Cell], segs: &[Seg]) -> f64 {
    let mut best = f64::INFINITY;
    for c in cells {
        if !in_region(outline, c.cx, c.cy) {
            return -1e6;
        }
        for &[a, b] in segs {
            let d = cell_seg_gap(c, a, b);
            if d < best {
                best = d;
            }
        }
    }
    best
}

/// Abstand der Öffnungen zum Aufhänge-Loch
fn hole_gap(cells: &[Cell], at: Option<XY>, r: f64) -> f64 {
    let Some(at) = at else { return f64::INFINITY };
    cells.iter().fold(f64::INFINITY, |m, c| mn(m, cell_seg_gap(c, at, at) - r))
}

// ---------- Anordnung ----------

fn grids(count: f64) -> Vec<(f64, f64)> {
    let g: &[(f64, f64)] = match count {
        c if c == 2.0 => &[(2.0, 1.0), (1.0, 2.0)],
        c if c == 3.0 => &[(3.0, 1.0), (1.0, 3.0), (2.0, 2.0)],
        c if c == 4.0 => &[(2.0, 2.0), (4.0, 1.0), (1.0, 4.0)],
        c if c == 5.0 => &[(3.0, 2.0), (5.0, 1.0), (1.0, 5.0)],
        c if c == 6.0 => &[(3.0, 2.0), (2.0, 3.0), (6.0, 1.0), (1.0, 6.0)],
        _ => &[(1.0, 1.0)],
    };
    g.to_vec()
}

/// Mittelpunkte um (0, 0): oben stehen bei ungerader Anzahl die wenigeren
fn grid_centers(n: f64, cols: f64, rows: f64, step_x: f64, step_y: f64) -> Vec<XY> {
    let mut out = Vec::new();
    let mut left = n;
    let mut r = 0.0;
    while r < rows {
        let in_row = (left / (rows - r)).floor();
        left -= in_row;
        let mut c = 0.0;
        while c < in_row {
            out.push([(c - (in_row - 1.0) / 2.0) * step_x, ((rows - 1.0) / 2.0 - r) * step_y]);
            c += 1.0;
        }
        r += 1.0;
    }
    if cols > 0.0 {
        out
    } else {
        Vec::new()
    }
}

#[derive(Clone, Debug)]
struct Layout {
    cols: f64,
    rows: f64,
    pockets: Vec<Cell>,
    gap: f64,
    wall: f64,
    text_box: Option<Bounds>,
}
fn bounds_json(b: &Option<Bounds>) -> Value {
    match b {
        Some(b) => json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 }),
        None => Value::Null,
    }
}
fn layout_json(l: &Layout) -> Value {
    json!({ "cols": l.cols, "rows": l.rows, "pockets": l.pockets.iter().map(cell_json).collect::<Vec<_>>(), "gap": l.gap, "wall": l.wall, "textBox": bounds_json(&l.text_box) })
}

struct Body {
    outline: Multi,
    hole: Multi,
    hole_at: Option<XY>,
    hole_r: f64,
    segs: Vec<Seg>,
}

fn ornament_opts(o: &CandyOptions, topper: Option<String>) -> OrnamentOptions {
    OrnamentOptions {
        shape: o.shape.clone(),
        size: o.size,
        points: o.points,
        hanger: o.hanger.clone(),
        hole_d: o.hole_d,
        inner: "engrave".into(),
        text_size: 100.0,
        border: false,
        deco: "none".into(),
        topper,
        ..Default::default()
    }
}

fn body_of(o: &CandyOptions) -> Result<Body, String> {
    let ob = ornament_body(&ornament_opts(o, Some(o.topper.clone())))?;
    let segs = segments(&ob.body);
    Ok(Body { outline: ob.body, hole: ob.hole, hole_at: ob.hole_at, hole_r: ob.hole_r, segs })
}

/// Größtes Textfeld (Seitenverhältnis aspect) auf der Mittellinie, frei von Kontur, Taschen und Loch
fn find_text_box(body: &Body, pockets: &[Cell], aspect: f64, margin: f64) -> Option<Bounds> {
    let b = bounds(&body.outline);
    let fits = |cy: f64, h: f64| -> bool {
        let w = h * aspect;
        let bx = Cell { cx: 0.0, cy, hw: w, hh: h, r: 0.0 };
        if !in_region(&body.outline, 0.0, cy) {
            return false;
        }
        for &[p, q] in &body.segs {
            if cell_seg_gap(&bx, p, q) < margin {
                return false;
            }
        }
        for c in pockets {
            if c.cx.abs() < w + c.hw + margin && (c.cy - cy).abs() < h + c.hh + margin {
                return false;
            }
        }
        match body.hole_at {
            None => true,
            Some(at) => cell_seg_gap(&bx, at, at) >= body.hole_r + margin,
        }
    };
    let (mut best_cy, mut best_h) = (0.0, 0.0);
    for k in 1..20 {
        let cy = b.y0 + ((b.y1 - b.y0) * k as f64) / 20.0;
        if !fits(cy, 0.25) {
            continue;
        }
        let (mut lo, mut hi) = (0.25, (b.y1 - b.y0) / 2.0);
        for _ in 0..10 {
            let m = (lo + hi) / 2.0;
            if fits(cy, m) {
                lo = m;
            } else {
                hi = m;
            }
        }
        if lo > best_h {
            best_cy = cy;
            best_h = lo;
        }
    }
    if best_h > 0.0 {
        Some(Bounds { x0: -best_h * aspect, y0: best_cy - best_h, x1: best_h * aspect, y1: best_cy + best_h })
    } else {
        None
    }
}

#[derive(Clone)]
struct Cand {
    cols: f64,
    rows: f64,
    cells: Vec<Cell>,
    wall: f64,
}

/// Taschen an der echten Kontur platzieren
fn place_pockets(o: &CandyOptions, body: &Body, aspect: f64) -> Result<Layout, String> {
    let win = window_size(o);
    let bar = if o.bar { o.bar_h } else { 0.0 };
    let (pw, ph) = (win.0, win.1 + bar);
    let r = if o.fill == "round" { win.0 / 2.0 } else { mn(mn(corner_r(o), pw / 2.0), ph / 2.0) };
    let (gap, target) = (min_wall(o.thickness), min_wall(o.thickness));
    let b = bounds(&body.outline);
    let steps = 48;
    let cells_at = |centers: &[XY], x: f64, y: f64| -> Vec<Cell> { centers.iter().map(|&[cx, cy]| Cell { cx: cx + x, cy: cy + y, hw: pw / 2.0, hh: ph / 2.0, r }).collect() };
    let wall = |cells: &[Cell]| mn(edge_gap(&body.outline, cells, &body.segs), hole_gap(cells, body.hole_at, body.hole_r));
    let margin = mx(2.0, o.thickness);
    let mut usable: Vec<Cand> = Vec::new();
    let mut fallback: Option<Cand> = None;
    let consider = |fallback: &mut Option<Cand>, c: &Cand| {
        if fallback.as_ref().is_none_or(|f| c.wall > f.wall) {
            *fallback = Some(c.clone());
        }
    };
    let truthy_aspect = aspect != 0.0 && !aspect.is_nan();
    for (cols, rows) in grids(o.count) {
        let centers = grid_centers(o.count, cols, rows, pw + gap, ph + gap);
        let scan = |x: f64| -> Vec<Cand> {
            (1..steps)
                .map(|k| {
                    let cells = cells_at(&centers, x, b.y0 + ((b.y1 - b.y0) * k as f64) / steps as f64);
                    let w = wall(&cells);
                    Cand { cols, rows, cells, wall: w }
                })
                .collect()
        };
        let mut list = scan(0.0);
        if !list.iter().any(|c| c.wall >= target) {
            // nur außermittig möglich (unsymmetrische Formen)?
            let w_all = b.x1 - b.x0;
            for f in [0.06, -0.06, 0.12, -0.12, 0.18, -0.18] {
                let other = scan(f * w_all);
                if other.iter().any(|c| c.wall >= target) {
                    list = other;
                    break;
                }
                for c in &other {
                    consider(&mut fallback, c);
                }
            }
        }
        for c in &list {
            consider(&mut fallback, c);
        }
        let good: Vec<&Cand> = list.iter().filter(|c| c.wall >= target).collect();
        if good.is_empty() {
            continue;
        }
        let (top, low) = (good.len() - 1, 0usize);
        let mut most = 0usize;
        for (i, c) in good.iter().enumerate() {
            if c.wall > good[most].wall {
                most = i;
            }
        }
        let between = |p: usize| good[js_round(p as f64 + (most as f64 - p as f64) / 2.0) as usize].clone();
        usable.extend([good[most].clone(), between(top), between(low), good[top].clone(), good[low].clone()]);
        if !truthy_aspect {
            break;
        }
    }
    let finish = |c: &Cand, bx: Option<Bounds>| Layout { cols: c.cols, rows: c.rows, pockets: c.cells.clone(), gap, wall: c.wall, text_box: bx };
    if usable.is_empty() {
        let c = fallback.ok_or("TypeError")?;
        let bx = if truthy_aspect { find_text_box(body, &c.cells, aspect, margin) } else { None };
        return Ok(finish(&c, bx));
    }
    if !truthy_aspect {
        return Ok(finish(&usable[0], None));
    }
    // genug Text reicht – dann zählt eine dicke Wand (zentrierte Lage steht vorn und gewinnt bei Gleichstand)
    let enough = o.size * 0.08;
    let (mut best, mut best_box, mut best_score): (Option<&Cand>, Option<Bounds>, f64) = (None, None, f64::NEG_INFINITY);
    for c in &usable {
        let bx = find_text_box(body, &c.cells, aspect, margin);
        let h = bx.map(|b| (b.y1 - b.y0) / 2.0).unwrap_or(0.0);
        let score = mn(h, enough) * 10.0 + mn(c.wall, 3.0 * o.thickness);
        if score > best_score + 1e-6 {
            best = Some(c);
            best_box = bx;
            best_score = score;
        }
    }
    let best = best.ok_or("TypeError")?;
    Ok(finish(best, best_box))
}

// ---------- Ringe ----------

fn close_ring(r: &[XY]) -> Vec<XY> {
    let mut out: Vec<XY> = Vec::new();
    for &p in r {
        if out.last().is_none_or(|l| hypot2(l[0] - p[0], l[1] - p[1]) > 1e-6) {
            out.push(p);
        }
    }
    if let (Some(&f), Some(&l)) = (out.first(), out.last()) {
        if hypot2(f[0] - l[0], f[1] - l[1]) > 1e-6 {
            out.push(f);
        }
    }
    out
}

/// Abgerundetes Rechteck als Fläche
fn cell_area(c: &Cell) -> Multi {
    let (kx, ky) = (c.hw - c.r, c.hh - c.r);
    let steps = if c.r > 0.0 { clamp((c.r * 1.5).ceil(), 4.0, 24.0) } else { 0.0 };
    let mut pts: Vec<XY> = Vec::new();
    for (sx, sy, a0) in [(1.0, -1.0, -90.0), (1.0, 1.0, 0.0), (-1.0, 1.0, 90.0), (-1.0, -1.0, 180.0)] {
        let mut i = 0.0;
        while i <= steps {
            let a = ((a0 + (i * 90.0) / mx(1.0, steps)) * PI) / 180.0;
            pts.push([c.cx + sx * kx + c.r * jsmath::cos(a), c.cy + sy * ky + c.r * jsmath::sin(a)]);
            i += 1.0;
        }
    }
    vec![vec![close_ring(&pts)]]
}

/// Fenster der Front zu einer Tasche: oben in der Tasche, darunter bleibt der Steg stehen
fn window_of(p: &Cell, o: &CandyOptions) -> Cell {
    let bar = if o.bar { o.bar_h } else { 0.0 };
    let r = if o.fill == "round" { p.hw } else { p.r };
    Cell { cy: p.cy + bar / 2.0, hh: p.hh - bar / 2.0, r, ..*p }
}

/// Die Füllung selbst (ohne Spiel), so wie sie unten in der Tasche liegt
fn sweet_of(p: &Cell, o: &CandyOptions) -> Cell {
    let c = o.clearance;
    let hw = p.hw - c / 2.0;
    let hh = if o.fill == "round" { hw } else { o.fill_h / 2.0 };
    Cell { cx: p.cx, cy: p.cy - p.hh + c / 2.0 + hh, hw, hh, r: if o.fill == "round" { hw } else { 0.0 } }
}

fn safe_diff(a: &Multi, b: &Multi) -> Result<Multi, String> {
    if b.is_empty() {
        Ok(a.clone())
    } else {
        polyclip::run(Op::Difference, &[a.clone(), b.clone()])
    }
}

fn msg(level: &str, key: &str, vars: Option<Value>) -> Value {
    let mut m = Map::new();
    m.insert("level".into(), json!(level));
    m.insert("key".into(), json!(key));
    if let Some(v) = vars {
        m.insert("vars".into(), v);
    }
    Value::Object(m)
}
fn is_error(msgs: &[Value]) -> bool {
    msgs.iter().any(|m| m["level"] == "error")
}

/// Alle Prüfungen auf Kontur und Anordnung (ohne die Teile selbst zu rechnen)
fn check_layout(o: &CandyOptions, body: &Body, layout: &Layout, middle: f64) -> Vec<Value> {
    let mut msgs = Vec::new();
    let t = o.thickness;
    let min = min_wall(t);
    let edge = edge_gap(&body.outline, &layout.pockets, &body.segs);
    let hole = hole_gap(&layout.pockets, body.hole_at, body.hole_r);
    if middle > CANDY_MAX_MIDDLE {
        msgs.push(msg("error", "ch.msg.tooMany", Some(json!({ "n": middle, "max": CANDY_MAX_MIDDLE }))));
    }
    if edge < 0.0 {
        msgs.push(msg("error", "ch.msg.tooLarge", None));
    } else if edge < t {
        msgs.push(msg("error", "ch.msg.edge", Some(json!({ "d": f1(edge), "min": f1(t) }))));
    } else if edge < min - 1e-6 {
        msgs.push(msg("warn", "ch.msg.wall", Some(json!({ "d": f1(edge), "min": f1(min) }))));
    }
    if hole < t {
        msgs.push(msg("error", "ch.msg.hole", Some(json!({ "d": f1(mx(0.0, hole)), "min": f1(t) }))));
    }
    if o.bar {
        let win = window_size(o);
        if o.bar_h < min {
            msgs.push(msg("warn", "ch.msg.barThin", Some(json!({ "d": f1(o.bar_h), "min": f1(min) }))));
        }
        if o.bar_h >= win.1 {
            msgs.push(msg("warn", "ch.msg.barTall", None));
        }
    }
    if o.fill == "rect" && o.router && ROUTER_R > safe_corner_r(o.clearance) + 1e-6 {
        msgs.push(msg("warn", "ch.msg.corner", Some(json!({ "r": ROUTER_R, "c": f1((ROUTER_R / safe_corner_r(1.0)) + 0.05) }))));
    }
    if middle > 8.0 && middle <= CANDY_MAX_MIDDLE {
        msgs.push(msg("warn", "ch.msg.thick", Some(json!({ "n": middle, "mm": f1(middle * t) }))));
    }
    msgs
}

/// Nur Prüfung ohne Text und Teile: passt das mit dieser Größe? (Vorschlag rechnet noch das Fenster; hier im Test geprüft)
#[cfg_attr(not(test), allow(dead_code))]
pub fn candy_fits(o: &CandyOptions) -> Result<bool, String> {
    if o.build == "flex" {
        return Ok(flex_holder(o, &OrnamentText::default())?["ok"] == true);
    }
    let body = body_of(o)?;
    let layout = place_pockets(o, &body, 0.0)?;
    Ok(!is_error(&check_layout(o, &body, &layout, mn(1.0, middle_layers(o.depth, o.clearance, o.thickness)))))
}

/// Kleinste Höhe (auf 5 mm gerundet), mit der die Öffnungen passen; None = auch sehr groß nicht
#[cfg_attr(not(test), allow(dead_code))]
pub fn suggest_size(o: &CandyOptions) -> Result<Option<f64>, String> {
    let (mut lo, mut hi) = (o.size, o.size);
    for _ in 0..14 {
        hi = mn(1000.0, hi * 1.25);
        if candy_fits(&CandyOptions { size: hi, ..o.clone() })? {
            break;
        }
        lo = hi;
        if hi >= 1000.0 {
            return Ok(None);
        }
    }
    for _ in 0..4 {
        let m = (lo + hi) / 2.0;
        if candy_fits(&CandyOptions { size: m, ..o.clone() })? {
            hi = m;
        } else {
            lo = m;
        }
    }
    let s = (hi / 5.0).ceil() * 5.0;
    Ok(if s <= 1000.0 { Some(s) } else { None })
}

/// Text-Rechteck zum Einpassen
fn text_bounds(text: &OrnamentText) -> Bounds {
    let mut b = bounds(&text.area);
    for l in &text.lines {
        for &[x, y] in &l.pts {
            b.x0 = mn(b.x0, x);
            b.x1 = mx(b.x1, x);
            b.y0 = mn(b.y0, y);
            b.y1 = mx(b.y1, y);
        }
    }
    b
}

fn part(kind: &str, index: usize, cut: &Multi, engrave: &Multi, lines: &[ScoreLine], slits: Option<&[ScoreLine]>) -> Value {
    let mut m = Map::new();
    m.insert("kind".into(), json!(kind));
    m.insert("index".into(), json!(index));
    m.insert("cut".into(), json!(cut));
    m.insert("engrave".into(), json!(engrave));
    m.insert("lines".into(), json!(lines));
    if let Some(s) = slits {
        m.insert("slits".into(), json!(s));
    }
    Value::Object(m)
}

fn rect_area(b: &Bounds) -> Multi {
    vec![vec![vec![[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1], [b.x0, b.y0]]]]
}

/// Fertiger Halter. Bei Fehlern: Teile und Meldungen trotzdem (für die Vorschau), aber ok = false
pub fn candy_holder(o: &CandyOptions, text: &OrnamentText) -> Result<Value, String> {
    if o.build == "flex" {
        return flex_holder(o, text);
    }
    let body = body_of(o)?;
    let tb = text_bounds(text);
    let (tw, th) = (tb.x1 - tb.x0, tb.y1 - tb.y0);
    let has_text = tw > 0.0 && th > 0.0;
    let layout = place_pockets(o, &body, if has_text { tw / th } else { 0.0 })?;
    let middle = middle_layers(o.depth, o.clearance, o.thickness);
    let mut msgs = check_layout(o, &body, &layout, middle);
    let windows: Vec<Cell> = layout.pockets.iter().map(|p| window_of(p, o)).collect();
    let pocket_area = union(&layout.pockets.iter().map(cell_area).collect::<Vec<_>>())?;
    let window_area = union(&windows.iter().map(cell_area).collect::<Vec<_>>())?;

    // Gravur auf der Front: Schrift und Motive, beide frei von Fenster und Tasche
    let (mut engrave, mut lines): (Multi, Vec<ScoreLine>) = (Vec::new(), Vec::new());
    if has_text {
        match layout.text_box {
            None => msgs.push(msg("warn", "ch.msg.textNoRoom", None)),
            Some(bx) => {
                let tx = fit_text(text, bx, o.text_size);
                let fitted = text_bounds(&tx);
                let line_h = fitted.y1 - fitted.y0;
                if line_h < 3.0 {
                    msgs.push(msg("warn", "ch.msg.textSmall", Some(json!({ "h": f1(line_h) }))));
                }
                if !tx.lines.is_empty() {
                    lines = tx.lines;
                } else if o.inner == "score" {
                    lines = outline_lines(&tx.area);
                } else {
                    engrave = tx.area;
                }
            }
        }
    }
    let base = if !body.hole.is_empty() { safe_diff(&body.outline, &body.hole)? } else { body.outline.clone() };
    let (mut front, mut mid) = (base.clone(), base.clone());
    let mut ok = !is_error(&msgs);
    match safe_diff(&base, &window_area) {
        Ok(f) => {
            front = f;
            match safe_diff(&base, &pocket_area) {
                Ok(m) => mid = m,
                Err(_) => {
                    ok = false;
                    msgs.push(msg("error", "ch.msg.tooLarge", None));
                }
            }
        }
        Err(_) => {
            ok = false;
            msgs.push(msg("error", "ch.msg.tooLarge", None));
        }
    }
    if o.deco != "none" {
        let mut keep_list = vec![grow(&pocket_area, 1.5, false)];
        if let (Some(bx), true) = (layout.text_box, has_text) {
            keep_list.push(rect_area(&bx));
        }
        let keep = union(&keep_list)?;
        let free = safe_diff(&body.outline, &keep)?;
        let oo = OrnamentOptions { deco: o.deco.clone(), ..ornament_opts(o, None) };
        let motifs = decorate(&oo, &free, None, mx(1.5, o.thickness / 2.0), body.hole_at.map(|a| (a, body.hole_r)));
        if !motifs.is_empty() {
            let mut all = vec![engrave];
            all.extend(motifs);
            engrave = union(&all)?;
        }
    }
    if !lines.is_empty() {
        lines = clip_lines(&lines, &front, 0.2);
    }
    // Zerfällt ein Teil in Stücke, fällt es beim Schneiden auseinander
    if ok && (front.len() > base.len() || mid.len() > base.len()) {
        ok = false;
        msgs.push(msg("error", "ch.msg.tooLarge", None));
    }

    let mut parts = vec![part("front", 0, &front, &engrave, &lines, None)];
    let shown = mn(middle, CANDY_MAX_MIDDLE);
    let mut i = 0.0;
    while i < shown {
        parts.push(part("middle", i as usize, &mid, &Vec::new(), &[], None));
        i += 1.0;
    }
    parts.push(part("back", 0, &base, &Vec::new(), &[], None));
    let bb = bounds(&body.outline);
    let sweets = union(&layout.pockets.iter().map(|p| cell_area(&sweet_of(p, o))).collect::<Vec<_>>())?;
    let mut out = Map::new();
    out.insert("parts".into(), json!(parts));
    out.insert("middle".into(), json!(middle));
    out.insert("total".into(), json!((middle + 2.0) * o.thickness));
    out.insert("layout".into(), layout_json(&layout));
    out.insert("outline".into(), json!(body.outline));
    out.insert("windows".into(), json!(windows.iter().map(cell_json).collect::<Vec<_>>()));
    out.insert("sweets".into(), json!(sweets));
    if let Some(at) = body.hole_at {
        out.insert("holeAt".into(), json!(at));
    }
    out.insert("holeR".into(), json!(body.hole_r));
    out.insert("w".into(), json!(bb.x1 - bb.x0));
    out.insert("h".into(), json!(bb.y1 - bb.y0));
    out.insert("msgs".into(), json!(msgs));
    out.insert("ok".into(), json!(ok));
    Ok(Value::Object(out))
}

// ---------- Bauart Faltstreifen ----------

/// Waagerechte Sehne durch x = 0 in Höhe y: [links, rechts] oder None
fn chord_at(segs: &[Seg], y: f64) -> Option<[f64; 2]> {
    let mut xs: Vec<f64> = Vec::new();
    for &[a, b] in segs {
        if (a[1] > y) != (b[1] > y) {
            xs.push(a[0] + ((y - a[1]) * (b[0] - a[0])) / (b[1] - a[1]));
        }
    }
    v8_sort(&mut xs, |p, q| {
        let d = p - q;
        if d < 0.0 {
            -1
        } else if d > 0.0 {
            1
        } else {
            0
        }
    });
    let mut i = 0;
    while i + 1 < xs.len() {
        if xs[i] <= 0.0 && xs[i + 1] >= 0.0 {
            return Some([xs[i], xs[i + 1]]);
        }
        i += 2;
    }
    None
}

/// Faltwinkel: F/2 + R·sin β + L·cos β = 0. None = die Seiten sind zu kurz, um sich zu treffen
fn fold_angle(floor: f64, band: f64, panel: f64) -> Option<f64> {
    let f = |b: f64| floor / 2.0 + (band / b) * jsmath::sin(b) + panel * jsmath::cos(b);
    let (mut lo, mut hi) = (PI / 2.0, PI * 0.98);
    if f(hi) > 0.0 {
        return None;
    }
    for _ in 0..50 {
        let m = (lo + hi) / 2.0;
        if f(m) > 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    Some((lo + hi) / 2.0)
}

/// Mittellinie des gefalteten Streifens (rechte Hälfte)
fn fold_profile(floor: f64, band: f64, panel: f64, angle: f64) -> Vec<XY> {
    let r = band / angle;
    let mut pts: Vec<XY> = vec![[0.0, 0.0], [floor / 2.0, 0.0]];
    for i in 1..=16 {
        let a = (angle * i as f64) / 16.0;
        pts.push([floor / 2.0 + r * jsmath::sin(a), r * (1.0 - jsmath::cos(a))]);
    }
    let [x, y] = pts[pts.len() - 1];
    pts.push([x + panel * jsmath::cos(angle), y + panel * jsmath::sin(angle)]);
    pts
}

/// Luft zwischen Punkten und der Innenseite des Zelts; negativ = stößt an oder liegt außerhalb
fn tent_gap(profile: &[XY], thickness: f64, pts: &[XY]) -> f64 {
    let mut best = f64::INFINITY;
    for &[x, y] in pts {
        let ax = x.abs();
        for i in 2..profile.len() {
            best = mn(best, seg_seg([ax, y], [ax, y], profile[i - 1], profile[i]) - thickness / 2.0);
        }
        let mut inside = false;
        for i in 1..profile.len() {
            let (p, q) = (profile[i - 1], profile[i]);
            if (p[1] > y) != (q[1] > y) && ax < p[0] + ((y - p[1]) * (q[0] - p[0])) / (q[1] - p[1]) {
                inside = true;
            }
        }
        if !inside {
            return -1.0;
        }
    }
    best
}

fn shift(m: &Multi, f: &dyn Fn(XY) -> XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&q| f(q)).collect()).collect()).collect()
}

fn flex_holder(o: &CandyOptions, text: &OrnamentText) -> Result<Value, String> {
    let body = body_of(o)?;
    let t = o.thickness;
    let mut msgs: Vec<Value> = Vec::new();
    let b0 = bounds(&body.outline);
    let win = window_size(o);
    let gap = min_wall(t);
    let round = o.fill == "round";
    let sh = if round { o.diameter } else { o.fill_h };
    let sd = if round { o.diameter } else { o.depth };
    let need = o.count * win.0 + (o.count - 1.0) * gap + 2.0 * t;
    let base_out = |outline: &Multi, hole_at: Option<XY>, w: f64, h: f64, text_box: Option<Bounds>| -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("middle".into(), json!(0));
        m.insert("total".into(), json!(t));
        m.insert("layout".into(), json!({ "cols": o.count, "rows": 1, "pockets": [], "gap": gap, "wall": 0, "textBox": bounds_json(&text_box) }));
        m.insert("outline".into(), json!(outline));
        m.insert("windows".into(), json!([]));
        m.insert("sweets".into(), json!([]));
        if let Some(at) = hole_at {
            m.insert("holeAt".into(), json!(at));
        }
        m.insert("holeR".into(), json!(body.hole_r));
        m.insert("w".into(), json!(w));
        m.insert("h".into(), json!(h));
        m
    };
    let empty = |key: &str| -> Value {
        let mut m = base_out(&body.outline, body.hole_at, b0.x1 - b0.x0, b0.y1 - b0.y0, None);
        m.insert("parts".into(), json!([]));
        m.insert("msgs".into(), json!([msg("error", key, None)]));
        m.insert("ok".into(), json!(false));
        Value::Object(m)
    };

    // Fußlinie der Seite: die tiefste Stelle, an der die Form breit genug für Füllung + Seitenstege ist
    let (mut yc, mut w_foot) = (f64::NAN, 0.0);
    let big_h = b0.y1 - b0.y0;
    let chords: Vec<(f64, f64)> = (0..299)
        .map(|i| {
            let y = b0.y0 + (big_h * (i + 1) as f64) / 300.0;
            let c = chord_at(&body.segs, y);
            (y, c.map(|c| mn(-c[0], c[1]) * 2.0).unwrap_or(0.0))
        })
        .collect();
    // nicht zu schmal gegenüber der Form: sonst säße z. B. eine Kugel auf einem dünnen Hals
    let widest = chords.iter().fold(f64::NEG_INFINITY, |m, c| mx(m, c.1));
    let target = mx(need, 0.6 * widest);
    if let Some(foot) = chords.iter().find(|c| c.1 >= target && c.1 >= need) {
        yc = foot.0;
        w_foot = foot.1;
    }
    if !yc.is_finite() {
        return Ok(empty("ch.msg.tooLarge"));
    }
    let clip_box: Multi = vec![vec![vec![[b0.x0 - 1.0, yc], [b0.x1 + 1.0, yc], [b0.x1 + 1.0, b0.y1 + 1.0], [b0.x0 - 1.0, b0.y1 + 1.0], [b0.x0 - 1.0, yc]]]];
    let clipped = polyclip::run(Op::Intersection, &[body.outline.clone(), clip_box])?;
    let main_part: Multi = clipped.into_iter().filter(|p| in_region(&vec![p.clone()], 0.0, yc + 0.01)).collect();
    if main_part.is_empty() {
        return Ok(empty("ch.msg.tooLarge"));
    }
    let panel = shift(&main_part, &|[x, y]| [x, y - yc]);
    let l_panel = bounds(&panel).y1;
    let hole_at: Option<XY> = body.hole_at.map(|h| [h[0], h[1] - yc]);
    if let Some(h) = hole_at {
        if h[1] - body.hole_r < t || !in_region(&panel, h[0], h[1]) {
            msgs.push(msg("error", "ch.msg.hole", Some(json!({ "d": 0, "min": f1(t) }))));
        }
    }
    if o.hanger == "none" {
        msgs.push(msg("warn", "ch.msg.flexTie", None));
    }
    if o.router {
        msgs.push(msg("warn", "ch.msg.flexLaser", None));
    }

    // Falten: Boden so lang wie die Füllung tief ist
    let f_len = mx(sd + o.clearance, 2.0 * t);
    let b_len = o.band_len;
    let angle = fold_angle(f_len, b_len, l_panel);
    let (mut profile, mut sweet_gap, mut height): (Vec<XY>, f64, f64) = (Vec::new(), -1.0, 0.0);
    let sy = t / 2.0;
    let sweet: Vec<XY> = if round {
        (0..36)
            .map(|i| {
                let a = (i as f64 / 36.0) * PI * 2.0;
                [(sd / 2.0) * jsmath::cos(a), sy + sh / 2.0 + (sh / 2.0) * jsmath::sin(a)]
            })
            .collect()
    } else {
        vec![[-sd / 2.0, sy], [sd / 2.0, sy], [sd / 2.0, sy + sh], [-sd / 2.0, sy + sh]]
    };
    match angle {
        None => msgs.push(msg("error", "ch.msg.tentTight", None)),
        Some(a) => {
            profile = fold_profile(f_len, b_len, l_panel, a);
            height = profile[profile.len() - 1][1];
            sweet_gap = tent_gap(&profile, t, &sweet);
            if sweet_gap < 0.0 {
                msgs.push(msg("error", "ch.msg.tentTight", None));
            }
            if b_len / a - t / 2.0 < t {
                msgs.push(msg("warn", "ch.msg.bendTight", Some(json!({ "min": f1((1.5 * t) * a) }))));
            }
        }
    }

    // Biegezonen: Muster aus dem Flex-Scharnier, Schnitte quer zum Streifen
    let sug = suggest_for_thickness(t);
    let sg = |k: &str| sug[k].as_f64().unwrap_or(f64::NAN);
    let hinge = living_hinge(&HingeOptions {
        pattern: "lines".into(),
        width: b_len,
        height: w_foot,
        panel: false,
        length: b_len,
        spacing: sg("spacing"),
        cut: mn(sg("cut"), mx(2.0 * sg("bridge"), (w_foot - 2.0 * sg("bridge")) * 0.6)),
        bridge: sg("bridge"),
        amplitude: 0.0,
        slot_width: 0.0,
        thickness: t,
    });
    for k in &hinge.warnings {
        msgs.push(msg("warn", k, None));
    }
    let mut slits: Vec<ScoreLine> = Vec::new();
    for l in &hinge.lines {
        slits.push(ScoreLine { closed: false, pts: l.pts.iter().map(|&[x, y]| [y - w_foot / 2.0, f_len / 2.0 + x]).collect() });
        slits.push(ScoreLine { closed: false, pts: l.pts.iter().map(|&[x, y]| [y - w_foot / 2.0, -f_len / 2.0 - x]).collect() });
    }

    // Streifen: Vorderseite oben, gespiegelte Rückseite unten
    let y0 = f_len / 2.0 + b_len;
    let hw = w_foot / 2.0;
    let front = shift(&panel, &|[x, y]| [x, y + y0]);
    let back = shift(&panel, &|[x, y]| [x, -y - y0]);
    let mid: Multi = vec![vec![vec![[-hw, -y0 - 0.02], [hw, -y0 - 0.02], [hw, y0 + 0.02], [-hw, y0 + 0.02], [-hw, -y0 - 0.02]]]];
    let mut strip = union(&[front, mid, back])?;
    let shift_hole = |sign: f64| -> Multi {
        match hole_at {
            Some(h) => cell_area(&Cell { cx: h[0], cy: sign * (h[1] + y0), hw: body.hole_r, hh: body.hole_r, r: body.hole_r }),
            None => Vec::new(),
        }
    };
    if hole_at.is_some() {
        strip = safe_diff(&strip, &union(&[shift_hole(1.0), shift_hole(-1.0)])?)?;
    }

    // Text und Motive auf der Vorderseite
    let (mut engrave, mut lines, mut text_box): (Multi, Vec<ScoreLine>, Option<Bounds>) = (Vec::new(), Vec::new(), None);
    let tb = text_bounds(text);
    let (tw, th) = (tb.x1 - tb.x0, tb.y1 - tb.y0);
    let up = |q: XY| -> XY { [q[0], q[1] + y0] };
    if tw > 0.0 && th > 0.0 {
        let segs = segments(&panel);
        let pb = Body { outline: panel.clone(), hole: Vec::new(), hole_at, hole_r: body.hole_r, segs };
        text_box = find_text_box(&pb, &[], tw / th, mx(2.0, t));
        match text_box {
            None => msgs.push(msg("warn", "ch.msg.textNoRoom", None)),
            Some(bx) => {
                let tx = fit_text(text, bx, o.text_size);
                let fit = text_bounds(&tx);
                if fit.y1 - fit.y0 < 3.0 {
                    msgs.push(msg("warn", "ch.msg.textSmall", Some(json!({ "h": f1(fit.y1 - fit.y0) }))));
                }
                let up_lines = |ls: &[ScoreLine]| -> Vec<ScoreLine> { ls.iter().map(|l| ScoreLine { closed: l.closed, pts: l.pts.iter().map(|&q| up(q)).collect() }).collect() };
                if !tx.lines.is_empty() {
                    lines = up_lines(&tx.lines);
                } else if o.inner == "score" {
                    lines = up_lines(&outline_lines(&tx.area));
                } else {
                    engrave = shift(&tx.area, &up);
                }
            }
        }
    }
    if o.deco != "none" {
        let keep: Multi = text_box.map(|b| rect_area(&b)).unwrap_or_default();
        let free = safe_diff(&panel, &keep)?;
        let oo = OrnamentOptions { deco: o.deco.clone(), ..ornament_opts(o, None) };
        let motifs = decorate(&oo, &free, None, mx(1.5, t / 2.0), hole_at.map(|a| (a, body.hole_r)));
        if !motifs.is_empty() {
            let mut all = vec![engrave];
            all.extend(motifs.iter().map(|m| shift(m, &|[x, y]| [x, y + y0])));
            engrave = union(&all)?;
        }
    }

    // Seitenstege: stehen an den Bodenkanten; Linien auf dem Boden zeigen, wo sie hingehören
    let mut side_parts: Vec<Value> = Vec::new();
    if o.bar {
        for sx in [-1.0, 1.0] {
            lines.push(ScoreLine { closed: false, pts: vec![[sx * (hw - t), -f_len / 2.0], [sx * (hw - t), f_len / 2.0]] });
        }
        let r = mn(mn(o.bar_h, f_len / 2.0), 2.0);
        let area = cell_area(&Cell { cx: f_len / 2.0, cy: o.bar_h / 2.0, hw: f_len / 2.0, hh: o.bar_h / 2.0, r });
        let flat = polyclip::run(Op::Union, &[area, vec![vec![vec![[0.0, 0.0], [f_len, 0.0], [f_len, r], [0.0, r], [0.0, 0.0]]]]])?;
        for i in 0..2 {
            side_parts.push(part("sideBar", i, &flat, &Vec::new(), &[], None));
        }
        if o.bar_h < gap {
            msgs.push(msg("warn", "ch.msg.barThin", Some(json!({ "d": f1(o.bar_h), "min": f1(gap) }))));
        }
        if o.bar_h >= sh {
            msgs.push(msg("warn", "ch.msg.barTall", None));
        }
        if !profile.is_empty() && tent_gap(&profile, t, &[[f_len / 2.0, sy + o.bar_h]]) < 0.0 {
            msgs.push(msg("warn", "ch.msg.sideBarTall", None));
        }
    }
    let mut parts = vec![part("strip", 0, &strip, &engrave, &lines, Some(&slits))];
    parts.extend(side_parts);
    if strip.len() > 1 {
        msgs.push(msg("error", "ch.msg.tooLarge", None));
    }
    let length = 2.0 * (l_panel + b_len) + f_len;
    let flex = json!({ "width": w_foot, "innerW": w_foot - 2.0 * t, "floor": f_len, "band": b_len, "panel": l_panel, "length": length, "angle": angle.unwrap_or(0.0),
        "height": height, "profile": profile, "sweet": sweet, "sweetGap": sweet_gap });
    let mut out = base_out(&panel, hole_at, w_foot, length, text_box);
    out.insert("parts".into(), json!(parts));
    out.insert("flex".into(), flex);
    let ok = !is_error(&msgs);
    out.insert("msgs".into(), json!(msgs));
    out.insert("ok".into(), json!(ok));
    Ok(Value::Object(out))
}

/// Gleich? Punkt für Punkt (letzte Stellen von Sinus/Kosinus mit 1e-9 Spielraum). None = gleich
/// Einzelschritte für die Tests (WebAssembly): op "middleLayers", "minWall", "safeCornerR", "windowSize", "windowOf",
/// "edgeGap", "holeGap", "foldAngle" ({ a }), "foldProfile", "tentGap"
#[allow(dead_code)] // die App braucht es nicht
pub fn parts(a: &Value) -> Result<Value, String> {
    let num = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or_else(|| k.to_string());
    let opts = || -> Result<CandyOptions, String> { serde_json::from_value(a.get("o").cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string()) };
    let cell = |v: &Value| Cell { cx: v["cx"].as_f64().unwrap_or(f64::NAN), cy: v["cy"].as_f64().unwrap_or(f64::NAN), hw: v["hw"].as_f64().unwrap_or(f64::NAN), hh: v["hh"].as_f64().unwrap_or(f64::NAN), r: v["r"].as_f64().unwrap_or(0.0) };
    let cells = || -> Result<Vec<Cell>, String> { Ok(a.get("cells").and_then(|v| v.as_array()).ok_or("cells")?.iter().map(cell).collect()) };
    let xys = |k: &str| -> Result<Vec<XY>, String> { serde_json::from_value(a.get(k).cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string()) };
    match a.get("op").and_then(|v| v.as_str()) {
        Some("middleLayers") => Ok(json!(middle_layers(num("depth")?, num("clearance")?, num("thickness")?))),
        Some("minWall") => Ok(json!(min_wall(num("t")?))),
        Some("safeCornerR") => Ok(json!(safe_corner_r(num("c")?))),
        Some("windowSize") => {
            let (w, h) = window_size(&opts()?);
            Ok(json!({ "w": w, "h": h }))
        }
        Some("windowOf") => Ok(cell_json(&window_of(&cell(a.get("p").ok_or("p")?), &opts()?))),
        Some("edgeGap") => {
            let outline: Multi = serde_json::from_value(a.get("outline").cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string())?;
            Ok(json!(edge_gap(&outline, &cells()?, &segments(&outline))))
        }
        Some("holeGap") => {
            let at: Option<XY> = serde_json::from_value(a.get("at").cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string())?;
            Ok(json!(hole_gap(&cells()?, at, num("r")?)))
        }
        Some("foldAngle") => Ok(json!({ "a": fold_angle(num("floor")?, num("band")?, num("panel")?) })),
        Some("foldProfile") => Ok(json!(fold_profile(num("floor")?, num("band")?, num("panel")?, num("angle")?))),
        Some("tentGap") => Ok(json!(tent_gap(&xys("profile")?, num("thickness")?, &xys("pts")?))),
        Some("settings") => Ok(candy_settings(a.get("raw").unwrap_or(&Value::Null))),
        _ => Err("op".into()),
    }
}

/// Auswahllisten wie ORNAMENT_SHAPES / ORNAMENT_TOPPERS / ORNAMENT_DECOS (ornament.ts, seasonShapes.ts) und THEMES (themes.ts)
const SETTINGS_SHAPES: [&str; 41] = [
    "ball", "star", "tree", "bell", "heart", "snowflake", "arch", "egg", "bunny", "pumpkin", "ghost", "bat", "flower", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom",
    "clover", "drop", "cloud", "apple", "shield", "house", "cat", "bear", "badge", "crown", "gem", "pear", "strawberry", "tulip", "dog", "fox", "pig", "frog", "owl", "penguin", "fish",
    "whale",
];
const SETTINGS_TOPPERS: [&str; 9] = ["none", "antlers", "bow", "cap", "bunny", "witch", "cat", "leaves", "flower"];
const SETTINGS_DECOS: [&str; 14] = ["none", "stars", "flakes", "trees", "hearts", "dots", "mixed", "eggs", "flowers", "bats", "pumpkins", "leaves", "suns",
    "butterflies"];
const SETTINGS_THEMES: [&str; 8] = ["christmas", "easter", "halloween", "spring", "summer", "autumn", "love", "all"];

/// Start-Werte wie CANDY_DEFAULTS in candyHolder.ts
fn candy_defaults() -> Map<String, Value> {
    let v = json!({ "build": "flex", "bandLen": 14.0, "theme": "christmas", "shape": "ball", "points": 5.0, "topper": "none", "deco": "none", "size": 90.0,
        "thickness": 3.0, "fill": "round", "diameter": 30.0, "fillW": 40.0, "fillH": 20.0, "depth": 9.0, "clearance": 0.5, "count": 1.0, "bar": false,
        "barH": 6.0, "hanger": "hole", "holeD": 4.0, "inner": "engrave", "textSize": 100.0, "router": false, "text": "", "line2": "", "font": "Pacifico",
        "bold": false });
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// slice(0, n) in UTF-16-Einheiten wie in JavaScript
fn utf16_cut(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

/// Einstellungen prüfen (können aus einer fremden Projektdatei stammen): nur bekannte Schlüssel mit der Art des Start-Werts
/// (wie matchDefaults in genRun.ts), Zahlen in ihren Grenzen, Listenwerte nur aus den Listen. Früher candySettings in candyHolder.ts
#[allow(dead_code)] // die App braucht es nicht (WebAssembly, Tests)
pub fn candy_settings(raw: &Value) -> Value {
    let mut o = candy_defaults();
    if let Value::Object(r) = raw {
        for (k, d) in candy_defaults() {
            let Some(v) = r.get(&k) else { continue };
            let take = match (&d, v) {
                (Value::Number(_), Value::Number(n)) => n.as_f64().is_some_and(f64::is_finite),
                (Value::Bool(_), Value::Bool(_)) => true,
                (Value::String(_), Value::String(_)) => true,
                _ => false,
            };
            if take {
                let v = match v {
                    Value::String(x) => json!(utf16_cut(x, 4000)),
                    _ => v.clone(),
                };
                o.insert(k, v);
            }
        }
    }
    let f = |o: &Map<String, Value>, k: &str| o.get(k).and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
    let clamp = |v: f64, lo: f64, hi: f64| mn(hi, mx(lo, v));
    let limits: [(&str, f64, f64, bool); 13] = [("points", 5.0, 12.0, true), ("size", 20.0, 1000.0, false), ("thickness", 0.5, 30.0, false),
        ("diameter", 3.0, 500.0, false), ("fillW", 3.0, 500.0, false), ("fillH", 3.0, 500.0, false), ("depth", 0.5, 200.0, false),
        ("clearance", 0.0, 5.0, false), ("count", 1.0, 6.0, true), ("barH", 1.0, 100.0, false), ("bandLen", 4.0, 100.0, false),
        ("holeD", 1.0, 30.0, false), ("textSize", 20.0, 100.0, false)];
    for (k, lo, hi, round) in limits {
        let v = clamp(f(&o, k), lo, hi);
        o.insert(k.into(), json!(if round { js_round(v) } else { v }));
    }
    let s = |o: &Map<String, Value>, k: &str| o.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let lists: [(&str, &[&str], &str); 8] = [("build", &["flex", "layers"], "flex"), ("shape", &SETTINGS_SHAPES, "ball"), ("topper", &SETTINGS_TOPPERS, "none"),
        ("deco", &SETTINGS_DECOS, "none"), ("theme", &SETTINGS_THEMES, "christmas"), ("fill", &["round", "rect"], "round"),
        ("hanger", &["hole", "ring", "none"], "hole"), ("inner", &["engrave", "score"], "engrave")];
    for (k, list, d) in lists {
        if !list.contains(&s(&o, k).as_str()) {
            o.insert(k.into(), json!(d));
        }
    }
    for k in ["text", "line2", "font"] {
        let v = utf16_cut(&s(&o, k), 60);
        o.insert(k.into(), json!(v));
    }
    Value::Object(o)
}

/// Für das Fenster (WebAssembly): kleinste passende Höhe, verpackt ({ size: Zahl oder null = auch sehr groß nicht })
#[allow(dead_code)] // die App braucht es nicht (WebAssembly, Tests)
pub fn suggest_json(o: &CandyOptions) -> Value {
    suggest_size(o).map(|s| json!({ "size": s })).unwrap_or_else(|e| json!({ "err": e }))
}

pub fn compare(got: &Value, want: &Value) -> Option<String> {
    exact_diff(got, want, "")
}

/// Rust rechnet selbst und vergleicht mit dem Ergebnis des Fensters (null = gleich, sonst die erste Stelle)
pub fn check(job: &Job, want: &Value) -> Value {
    let got = candy_holder(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e }));
    match compare(&got, want) {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn parts_answer_the_helpers() {
        assert_eq!(parts(&json!({ "op": "middleLayers", "depth": 9, "clearance": 0, "thickness": 3 })).unwrap(), json!(3.0));
        assert_eq!(parts(&json!({ "op": "foldAngle", "floor": 100, "band": 5, "panel": 10 })).unwrap(), json!({ "a": null }));
        assert!(parts(&json!({ "op": "x" })).is_err());
    }
    #[test]
    fn same_candy_holders_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("candyholder-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        let cases = all["holders"].as_array().unwrap();
        assert!(cases.len() >= 30);
        for c in cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = candy_holder(&job.o, &job.text).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(compare(&got, &c["want"]), None, "{}", c["name"]);
        }
        let sizes = all["sizes"].as_array().unwrap();
        for c in sizes {
            let o: CandyOptions = serde_json::from_value(c["o"].clone()).unwrap();
            let got = suggest_size(&o).map(|s| json!(s)).unwrap_or_else(|e| json!({ "err": e }));
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "suggest {}", c["name"]);
        }
        println!("{} candy holders and {} size suggestions the same as candyHolder.ts", cases.len(), sizes.len());
    }

    #[test]
    fn settings_are_checked() {
        assert_eq!(candy_settings(&Value::Null), Value::Object(candy_defaults()));
        assert_eq!(candy_settings(&json!([1, 2])), Value::Object(candy_defaults()));
        let bad = candy_settings(&json!({ "shape": "<img>", "thickness": -3, "size": 1e9, "count": 99, "fill": "x", "hanger": "y", "theme": "z",
            "inner": 5, "depth": "9", "text": "x".repeat(99), "points": 7.6, "other": 1 }));
        assert_eq!(bad["shape"], "ball");
        assert_eq!(bad["thickness"], 0.5);
        assert_eq!(bad["size"], 1000.0);
        assert_eq!(bad["count"], 6.0);
        assert_eq!(bad["points"], 8.0);
        assert_eq!(bad["fill"], "round");
        assert_eq!(bad["hanger"], "hole");
        assert_eq!(bad["theme"], "christmas");
        assert_eq!(bad["inner"], "engrave");
        assert_eq!(bad["depth"], 9.0);
        assert_eq!(bad["text"].as_str().unwrap().len(), 60);
        assert!(bad.get("other").is_none());
        let good = candy_settings(&json!({ "shape": "mushroom", "topper": "witch", "deco": "butterflies", "theme": "love", "build": "layers", "bar": true }));
        assert_eq!((good["shape"].as_str(), good["topper"].as_str(), good["deco"].as_str()), (Some("mushroom"), Some("witch"), Some("butterflies")));
        assert_eq!((good["theme"].as_str(), good["build"].as_str(), good["bar"].as_bool()), (Some("love"), Some("layers"), Some(true)));
        // halbe Zeichen (UTF-16) wie in JavaScript gezählt
        assert_eq!(candy_settings(&json!({ "text": "😀".repeat(40) }))["text"].as_str().unwrap().chars().count(), 30);
    }
}
