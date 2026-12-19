//! 3D-MODELL IN SCHICHTEN – für den Laser (oder die Fräse): das Modell wird in Platten der Materialdicke zerlegt, jede
//! Platte als Umriss mit Löchern, alle nebeneinander auf dem Bett. Ausgeschnitten und übereinander geklebt entsteht das
//! Modell wieder.
//!
//! Geschnitten wird in der Mitte jeder Platte (stlslice.rs). Dazu, wenn gewünscht: Nummer auf jeder Platte, der Umriss
//! der nächsten Platte als Anreiß-Linie (nur dort, wo er auf dieser Platte liegt) und zwei Passstift-Löcher, die durch
//! alle Platten gehen. Nur Rechnung, keine Oberfläche (die ist src-ui/stllayw.rs).

use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::{offset_polygon, point_in_poly};
use crate::singleline::{trace, TextParams};
use crate::stlslice::{slab_index, slice_mesh, View, Welded};

/// mehr Platten rechnet das Fenster nicht (Schutz vor 0,01 mm Materialdicke)
pub const MAX_LAYERS: usize = 400;

#[derive(Clone, Debug)]
pub struct Opts {
    /// Materialdicke (mm)
    pub thickness: f64,
    /// Größe des Modells (1 = wie in der Datei)
    pub scale: f64,
    /// Breite des Betts (mm): so breit wird eine Reihe höchstens
    pub bed_w: f64,
    /// Abstand zwischen den Platten (mm)
    pub gap: f64,
    /// Rand links und unten (mm)
    pub margin: f64,
    pub numbers: bool,
    pub outline: bool,
    pub pins: bool,
    pub pin_dia: f64,
    /// Ringscheiben: nur ein Rand dieser Breite bleibt stehen, die Mitte fällt weg (mm, 0 = volle Platten)
    pub wall: f64,
    /// bei Ringscheiben: unterste und oberste Platte bleiben voll (Boden und Deckel)
    pub solid_ends: bool,
}

pub type Pt = [f64; 2];

/// eine Platte, schon an ihrem Platz auf dem Bett (mm, Y nach oben)
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    /// Nummer ab 1, von unten nach oben
    pub no: usize,
    /// Name statt der Nummer (Steckmodelle: „A3“, „B1“ – meshweave.rs); leer = Nummer
    pub name: String,
    pub outers: Vec<Vec<Pt>>,
    pub holes: Vec<Vec<Pt>>,
    /// Anreiß-Linien: Umriss der nächsten Platte (offene Linien)
    pub marks: Vec<Vec<Pt>>,
    /// Nummer als offene Linien (Einzellinien-Schrift)
    pub number: Vec<Vec<Pt>>,
    /// Mitte der Passstift-Löcher
    pub pins: Vec<Pt>,
}

#[derive(Clone, Debug, Default)]
pub struct Layers {
    pub sheets: Vec<Sheet>,
    /// belegter Platz
    pub w: f64,
    pub h: f64,
    /// offene Linien im Modell (undicht) – die Platte ist dann vielleicht nicht vollständig
    pub open: usize,
    /// Passstifte gewünscht, aber keine Stelle liegt in allen Platten
    pub no_pins: bool,
    /// Platten ohne Umriss (Hohlraum im Modell, z. B. zwei getrennte Teile übereinander)
    pub empty: usize,
    /// breiter als das Bett
    pub too_wide: bool,
    /// Ringscheiben: eingesparter Anteil des Materials (0 … 1)
    pub saved: f64,
    /// Ringscheiben: Platten, deren Rand die nächste Platte nirgends berührt (dort hält kein Leim)
    pub no_touch: usize,
}

fn area(p: &[Pt]) -> f64 {
    let n = p.len();
    (0..n).map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1]).sum::<f64>() / 2.0
}
fn inside(p: Pt, outers: &[Vec<Pt>], holes: &[Vec<Pt>]) -> bool {
    let hit = |l: &Vec<Pt>| point_in_poly(p[0], p[1], l);
    outers.iter().any(hit) && !holes.iter().any(hit)
}
fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
/// Abstand zum Rand; negativ = außerhalb des Materials
pub fn clearance(p: Pt, s: &Sheet) -> f64 {
    let mut d = f64::INFINITY;
    for l in s.outers.iter().chain(&s.holes) {
        for i in 0..l.len() {
            d = d.min(seg_dist(p, l[i], l[(i + 1) % l.len()]));
        }
    }
    if inside(p, &s.outers, &s.holes) {
        d
    } else {
        -d
    }
}

/// Material einer Platte als Flächen (jeder Umriss mit den Löchern darin)
fn material(s: &Sheet) -> Multi {
    let all: Multi = s.outers.iter().map(|o| vec![o.clone()]).collect();
    if s.holes.is_empty() || all.is_empty() {
        return all;
    }
    let holes: Multi = s.holes.iter().map(|h| vec![h.clone()]).collect();
    polyclip::run(Op::Difference, &[all.clone(), holes]).unwrap_or(all)
}

fn multi_area(m: &Multi) -> f64 {
    m.iter().map(|p| p.iter().enumerate().map(|(i, r)| if i == 0 { area(r).abs() } else { -area(r).abs() }).sum::<f64>()).sum()
}

/// Ringscheibe: von der Platte bleibt nur ein Rand der Breite `wall` stehen. Teile, die schmaler sind als zwei
/// Wände, bleiben voll (dort ist nichts zum Aushöhlen).
fn ring_of(s: &Sheet, wall: f64) -> Option<(Vec<Vec<Pt>>, Vec<Vec<Pt>>)> {
    let mut inner: Multi = vec![];
    for o in &s.outers {
        for q in offset_polygon(o, -wall, 0.05) {
            if area(&q).abs() >= 1.0 {
                inner.push(vec![q]);
            }
        }
    }
    if inner.is_empty() {
        return None;
    }
    let mut grown: Multi = vec![];
    for h in &s.holes {
        for q in offset_polygon(h, wall, 0.05) {
            grown.push(vec![q]);
        }
    }
    if !grown.is_empty() {
        inner = polyclip::run(Op::Difference, &[inner, grown]).ok()?;
    }
    let ring = polyclip::run(Op::Difference, &[material(s), inner]).ok()?;
    let (mut outers, mut holes) = (vec![], vec![]);
    for p in ring {
        for (i, r) in p.into_iter().enumerate() {
            if r.len() < 3 || area(&r).abs() < 1.0 {
                continue;
            }
            if i == 0 { outers.push(r) } else { holes.push(r) }
        }
    }
    (!outers.is_empty()).then_some((outers, holes))
}

/// wie viele Platten ein Modell braucht
pub fn count(height: f64, thickness: f64) -> usize {
    if !(height > 0.0 && thickness > 0.0) {
        return 0;
    }
    // ein Rest unter 1 % der Dicke ist Rundung, keine eigene Platte
    (height / thickness - 0.01).ceil().max(1.0) as usize
}

/// Linie (geschlossen) in Stücke teilen, die innerhalb der Platte liegen
fn clip_inside(l: &[Pt], s: &Sheet, out: &mut Vec<Vec<Pt>>) {
    let (n, start) = (l.len(), out.len());
    let mut cur: Vec<Pt> = vec![];
    let mut all = true;
    let push = |cur: &mut Vec<Pt>, out: &mut Vec<Vec<Pt>>| {
        let len: f64 = cur.windows(2).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum();
        if cur.len() > 1 && len > 0.5 {
            out.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        let k = ((b[0] - a[0]).hypot(b[1] - a[1]) / 1.0).ceil().max(1.0) as usize;
        for j in 0..k {
            let (t0, t1) = (j as f64 / k as f64, (j + 1) as f64 / k as f64);
            let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            // auf dem Rand selbst (gleiche Umrisse übereinander) keine Anreiß-Linie: dort wird ohnehin geschnitten
            if clearance(at((t0 + t1) / 2.0), s) > 0.4 {
                if cur.is_empty() {
                    cur.push(at(t0));
                }
                cur.push(at(t1));
            } else {
                all = false;
                push(&mut cur, out);
            }
        }
    }
    let first = out.len();
    push(&mut cur, out);
    // ganz innen: unnötige Zwischenpunkte weg
    if all && out.len() > first {
        let mut whole: Vec<Pt> = l.to_vec();
        whole.push(l[0]);
        out[first] = whole;
    }
    for p in out[start..].iter_mut() {
        straighten(p);
    }
}
/// Zwischenpunkte auf geraden Stücken weglassen
fn straighten(p: &mut Vec<Pt>) {
    if p.len() < 3 {
        return;
    }
    let mut q = vec![p[0]];
    for i in 1..p.len() - 1 {
        let a = q[q.len() - 1];
        if seg_dist(p[i], a, p[i + 1]) > 1e-6 {
            q.push(p[i]);
        }
    }
    q.push(p[p.len() - 1]);
    *p = q;
}

/// Zwei Stellen, die in allen Platten im Material liegen – möglichst weit auseinander
fn pin_places(sheets: &[Sheet], need: f64) -> Vec<Pt> {
    let Some(first) = sheets.iter().min_by(|a, b| a.outers.iter().map(|o| area(o).abs()).sum::<f64>().total_cmp(&b.outers.iter().map(|o| area(o).abs()).sum::<f64>()))
    else {
        return vec![];
    };
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in first.outers.iter().flatten() {
        x0 = x0.min(p[0]);
        x1 = x1.max(p[0]);
        y0 = y0.min(p[1]);
        y1 = y1.max(p[1]);
    }
    let step = ((x1 - x0).max(y1 - y0) / 40.0).max(0.5);
    let mut good: Vec<Pt> = vec![];
    let mut y = y0 + step / 2.0;
    while y < y1 {
        let mut x = x0 + step / 2.0;
        while x < x1 {
            let p = [x, y];
            if clearance(p, first) >= need && sheets.iter().all(|s| clearance(p, s) >= need) {
                good.push(p);
            }
            x += step;
        }
        y += step;
    }
    let mut best: Option<(f64, Pt, Pt)> = None;
    for (i, a) in good.iter().enumerate() {
        for b in &good[i + 1..] {
            let d = (a[0] - b[0]).hypot(a[1] - b[1]);
            // zu dicht beieinander hält die Platten nicht gerade
            if d >= need * 3.0 && best.is_none_or(|x| d > x.0) {
                best = Some((d, *a, *b));
            }
        }
    }
    match best {
        Some((_, a, b)) => vec![a, b],
        None => vec![],
    }
}

/// Größte Lücke im Material: Mitte für die Nummer (Punkt mit dem größten Abstand zum Rand) und dieser Abstand
pub fn label_spot(s: &Sheet) -> Option<(Pt, f64)> {
    let big = s.outers.iter().max_by(|a, b| area(a).abs().total_cmp(&area(b).abs()))?;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in big {
        x0 = x0.min(p[0]);
        x1 = x1.max(p[0]);
        y0 = y0.min(p[1]);
        y1 = y1.max(p[1]);
    }
    let mut best: Option<(Pt, f64)> = None;
    for i in 0..24 {
        for j in 0..24 {
            let p = [x0 + (x1 - x0) * (i as f64 + 0.5) / 24.0, y0 + (y1 - y0) * (j as f64 + 0.5) / 24.0];
            let mut d = clearance(p, s);
            for q in &s.pins {
                d = d.min((p[0] - q[0]).hypot(p[1] - q[1]) - 3.0);
            }
            if best.is_none_or(|b| d > b.1) {
                best = Some((p, d));
            }
        }
    }
    best.filter(|b| b.1 > 0.8)
}

pub fn number_lines(text: &str, at: Pt, room: f64) -> Vec<Vec<Pt>> {
    let text = text.to_string();
    let mut h = (room * 1.1).clamp(1.5, 8.0);
    let get = |h: f64| {
        trace(&TextParams {
            text: text.clone(),
            height_mm: h,
            letter_spacing: 0.0,
            width_mm: 0.0,
            line_spacing: 140.0,
            align: "left".into(),
            italic: false,
        })
    };
    let mut t = get(h);
    // die Nummer muss in den freien Kreis passen
    let half = t.width.hypot(t.height) / 2.0;
    if half > room && half > 0.0 {
        h *= room / half;
        if h < 1.2 {
            return vec![];
        }
        t = get(h);
    }
    let (ox, oy) = (at[0] - t.width / 2.0, at[1] - t.height / 2.0);
    t.loops
        .iter()
        .zip(&t.closed)
        .map(|(l, c)| {
            let mut v: Vec<Pt> = l.iter().map(|q| [q[0] + ox, q[1] + oy]).collect();
            if *c {
                if let Some(&f) = v.first() {
                    v.push(f);
                }
            }
            v
        })
        .filter(|v| v.len() > 1)
        .collect()
}

pub fn layers(m: &Welded, vc: &View, o: &Opts) -> Result<Layers, String> {
    let k = o.scale;
    let span = (vc.max_w - vc.min_w) * k;
    let n = count(span, o.thickness);
    if n == 0 {
        return Err("thickness".into());
    }
    if n > MAX_LAYERS {
        return Err("many".into());
    }
    let slab = slab_index(m, vc);
    let mut out = Layers::default();
    for i in 0..n {
        let (lo, hi) = (i as f64 * o.thickness, ((i + 1) as f64 * o.thickness).min(span));
        let s = slice_mesh(m, vc, &slab, vc.min_w + (lo + hi) / 2.0 / k);
        out.open += s.open_count;
        let mut sh = Sheet { no: i + 1, ..Default::default() };
        for l in s.loops.iter().filter(|l| l.closed) {
            let pts: Vec<Pt> = l.points.iter().map(|p| [p.u * k, p.v * k]).collect();
            // Krümel unter 1 mm² brennen nur weg
            if area(&pts).abs() < 1.0 {
                continue;
            }
            if l.is_hole {
                sh.holes.push(pts);
            } else {
                sh.outers.push(pts);
            }
        }
        out.sheets.push(sh);
    }
    out.empty = out.sheets.iter().filter(|s| s.outers.is_empty()).count();
    if o.wall > 0.0 {
        let full: Vec<usize> = (0..out.sheets.len()).filter(|i| !out.sheets[*i].outers.is_empty()).collect();
        let before: f64 = out.sheets.iter().map(|s| multi_area(&material(s))).sum();
        for (k, i) in full.iter().enumerate() {
            if o.solid_ends && (k == 0 || k + 1 == full.len()) {
                continue;
            }
            if let Some((outers, holes)) = ring_of(&out.sheets[*i], o.wall) {
                out.sheets[*i].outers = outers;
                out.sheets[*i].holes = holes;
            }
        }
        let after: f64 = out.sheets.iter().map(|s| multi_area(&material(s))).sum();
        out.saved = if before > 0.0 { (1.0 - after / before).clamp(0.0, 1.0) } else { 0.0 };
        // Leimfläche zur nächsten Platte
        for w in full.windows(2) {
            let (a, b) = (material(&out.sheets[w[0]]), material(&out.sheets[w[1]]));
            let touch = polyclip::run(Op::Intersection, &[a, b]).map(|m| multi_area(&m)).unwrap_or(0.0);
            if touch < 1.0 {
                out.no_touch += 1;
            }
        }
    }
    // Anreiß-Linien: Umriss der nächsten Platte
    if o.outline {
        for i in 0..out.sheets.len().saturating_sub(1) {
            let next: Vec<Vec<Pt>> = out.sheets[i + 1].outers.clone();
            let mut marks = vec![];
            for l in &next {
                clip_inside(l, &out.sheets[i], &mut marks);
            }
            out.sheets[i].marks = marks;
        }
    }
    if o.pins && o.pin_dia > 0.0 {
        let full: Vec<Sheet> = out.sheets.iter().filter(|s| !s.outers.is_empty()).cloned().collect();
        let pins = pin_places(&full, o.pin_dia / 2.0 + 1.5);
        out.no_pins = pins.is_empty();
        for s in out.sheets.iter_mut().filter(|s| !s.outers.is_empty()) {
            s.pins = pins.clone();
        }
    }
    if o.numbers {
        for s in out.sheets.iter_mut() {
            if let Some((p, d)) = label_spot(s) {
                s.number = number_lines(&s.no.to_string(), p, d);
            }
        }
    }
    arrange(&mut out, o);
    Ok(out)
}

/// Platten in Reihen nebeneinander legen (von links unten)
pub fn arrange(out: &mut Layers, o: &Opts) {
    out.sheets.retain(|s| !s.outers.is_empty());
    let (mut x, mut y, mut row) = (o.margin, o.margin, 0.0f64);
    let limit = o.bed_w - o.margin;
    for s in out.sheets.iter_mut() {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in s.outers.iter().flatten() {
            x0 = x0.min(p[0]);
            x1 = x1.max(p[0]);
            y0 = y0.min(p[1]);
            y1 = y1.max(p[1]);
        }
        let (w, h) = (x1 - x0, y1 - y0);
        if x > o.margin && x + w > limit {
            x = o.margin;
            y += row + o.gap;
            row = 0.0;
        }
        out.too_wide |= x + w > limit + 1e-6;
        let (dx, dy) = (x - x0, y - y0);
        let mv = |l: &mut Vec<Vec<Pt>>| {
            for p in l.iter_mut().flatten() {
                p[0] += dx;
                p[1] += dy;
            }
        };
        mv(&mut s.outers);
        mv(&mut s.holes);
        mv(&mut s.marks);
        mv(&mut s.number);
        for p in s.pins.iter_mut() {
            p[0] += dx;
            p[1] += dy;
        }
        out.w = out.w.max(x + w);
        out.h = out.h.max(y + h);
        x += w + o.gap;
        row = row.max(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stlslice::view_coords;

    /// Quader als verschweißtes Netz (12 Dreiecke)
    fn boxes(list: &[[f64; 6]]) -> Welded {
        let mut w = Welded { x: vec![], y: vec![], z: vec![], tris: vec![] };
        for b in list {
            let n = w.x.len() as u32;
            for i in 0..8 {
                w.x.push(if i & 1 == 0 { b[0] } else { b[3] });
                w.y.push(if i & 2 == 0 { b[1] } else { b[4] });
                w.z.push(if i & 4 == 0 { b[2] } else { b[5] });
            }
            for t in [[0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4], [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5]] {
                w.tris.extend(t.iter().map(|k| k + n));
            }
        }
        w
    }
    fn opts() -> Opts {
        Opts { thickness: 3.0, scale: 1.0, bed_w: 200.0, gap: 5.0, margin: 10.0, numbers: false, outline: false, pins: false, pin_dia: 4.0, wall: 0.0, solid_ends: false }
    }

    #[test]
    fn ring_slices_keep_only_a_wall() {
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 20.0, 15.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &Opts { wall: 4.0, ..opts() }).unwrap();
        assert_eq!(r.sheets.len(), 5);
        for sh in &r.sheets {
            // a 40 × 20 frame with a 32 × 12 window
            assert_eq!(sh.outers.len(), 1);
            assert_eq!(sh.holes.len(), 1);
            assert!((area(&sh.outers[0]).abs() - 800.0).abs() < 1e-6);
            assert!((area(&sh.holes[0]).abs() - 384.0).abs() < 1e-6);
        }
        assert!((r.saved - 384.0 / 800.0).abs() < 1e-9);
        assert_eq!(r.no_touch, 0);
        // solid ends: bottom and top stay whole
        let r = layers(&m, &vc, &Opts { wall: 4.0, solid_ends: true, ..opts() }).unwrap();
        let holes: Vec<usize> = r.sheets.iter().map(|s| s.holes.len()).collect();
        assert_eq!(holes, vec![0, 1, 1, 1, 0]);
        assert!((r.saved - 3.0 * 384.0 / 4000.0).abs() < 1e-9);
        // wider than half the part: nothing to hollow, the sheet stays whole
        let r = layers(&m, &vc, &Opts { wall: 12.0, ..opts() }).unwrap();
        assert!(r.sheets.iter().all(|s| s.holes.is_empty()) && r.saved == 0.0);
    }

    #[test]
    fn ring_slices_find_rings_that_do_not_touch() {
        // a 40 × 40 block, on top a 6 × 6 block in the middle: it stands in the window of the ring below
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 40.0, 6.0], [17.0, 17.0, 6.0, 23.0, 23.0, 9.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &Opts { wall: 3.0, ..opts() }).unwrap();
        assert_eq!(r.sheets.len(), 3);
        // narrower than two walls: stays whole
        assert!(r.sheets[2].holes.is_empty());
        assert_eq!(r.no_touch, 1);
        // with a solid lid the stack holds together
        let r = layers(&m, &vc, &Opts { wall: 3.0, solid_ends: true, ..opts() }).unwrap();
        assert_eq!(r.no_touch, 1, "the middle ring still misses the small block");
        let solid = layers(&m, &vc, &opts()).unwrap();
        assert_eq!(solid.no_touch, 0, "only counted for ring slices");
    }

    #[test]
    fn counts_sheets() {
        assert_eq!(count(30.0, 3.0), 10);
        assert_eq!(count(30.001, 3.0), 10);
        assert_eq!(count(31.0, 3.0), 11);
        assert_eq!(count(1.0, 3.0), 1);
        assert_eq!(count(30.0, 0.0), 0);
    }

    #[test]
    fn a_box_gives_equal_sheets_in_rows() {
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 20.0, 15.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &opts()).unwrap();
        assert_eq!(r.sheets.len(), 5);
        assert_eq!((r.open, r.empty), (0, 0));
        // 200 breit, Rand 10: vier Platten à 40 + 5 passen in eine Reihe, die fünfte kommt darüber
        let left: Vec<f64> = r.sheets.iter().map(|s| s.outers[0].iter().fold(f64::INFINITY, |a, p| a.min(p[0]))).collect();
        let low: Vec<f64> = r.sheets.iter().map(|s| s.outers[0].iter().fold(f64::INFINITY, |a, p| a.min(p[1]))).collect();
        assert_eq!(left, [10.0, 55.0, 100.0, 145.0, 10.0]);
        assert_eq!(low, [10.0, 10.0, 10.0, 10.0, 35.0]);
        assert!((area(&r.sheets[2].outers[0]).abs() - 800.0).abs() < 1e-6);
        assert!(!r.too_wide);
    }

    #[test]
    fn scale_changes_size_and_number() {
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 20.0, 15.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &Opts { scale: 2.0, ..opts() }).unwrap();
        assert_eq!(r.sheets.len(), 10);
        assert!((area(&r.sheets[0].outers[0]).abs() - 3200.0).abs() < 1e-6);
    }

    #[test]
    fn steps_get_marks_for_the_next_sheet_and_pins_go_through_all() {
        // Stufe: unten 40 × 40, oben 20 × 20 in der Mitte
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 40.0, 3.0], [10.0, 10.0, 3.0, 30.0, 30.0, 6.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &Opts { outline: true, pins: true, pin_dia: 3.0, numbers: true, ..opts() }).unwrap();
        assert_eq!(r.sheets.len(), 2);
        let mk = &r.sheets[0].marks;
        assert_eq!(mk.len(), 1);
        assert_eq!(mk[0].len(), 5);
        assert!(r.sheets[1].marks.is_empty());
        assert!(!r.no_pins);
        for s in &r.sheets {
            assert_eq!(s.pins.len(), 2);
            for p in &s.pins {
                assert!(clearance(*p, s) >= 3.0 - 1e-9);
            }
            assert!(!s.number.is_empty());
        }
        // gleiche Lage im Modell: der Abstand der beiden Stifte ist in jeder Platte gleich
        let d = |s: &Sheet| [s.pins[1][0] - s.pins[0][0], s.pins[1][1] - s.pins[0][1]];
        let (a, b) = (d(&r.sheets[0]), d(&r.sheets[1]));
        assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    }

    #[test]
    fn same_outline_above_needs_no_mark() {
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 20.0, 15.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &Opts { outline: true, ..opts() }).unwrap();
        assert!(r.sheets.iter().all(|s| s.marks.is_empty()));
    }

    #[test]
    fn no_place_for_pins_is_said() {
        // zwei Türme, die sich nicht überdecken
        let m = boxes(&[[0.0, 0.0, 0.0, 20.0, 20.0, 3.0], [30.0, 0.0, 3.0, 50.0, 20.0, 6.0]]);
        let vc = view_coords(&m, "top").unwrap();
        let r = layers(&m, &vc, &Opts { pins: true, ..opts() }).unwrap();
        assert!(r.no_pins);
        assert!(r.sheets.iter().all(|s| s.pins.is_empty()));
    }

    #[test]
    fn refuses_nonsense() {
        let m = boxes(&[[0.0, 0.0, 0.0, 40.0, 20.0, 15.0]]);
        let vc = view_coords(&m, "top").unwrap();
        assert_eq!(layers(&m, &vc, &Opts { thickness: 0.0, ..opts() }).unwrap_err(), "thickness");
        assert_eq!(layers(&m, &vc, &Opts { thickness: 0.01, ..opts() }).unwrap_err(), "many");
        assert!(layers(&m, &vc, &Opts { bed_w: 30.0, ..opts() }).unwrap().too_wide);
    }
}
