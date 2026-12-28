//! SPANNHILFEN für Laser- und Fräsbett: „cam" = Exzenterspanner mit Anschlägen, „wedge" = Keilpaare, „step" = Spannpratze auf einem
//! Treppenbock, „pins" = Haken und Stopper für einen Wabentisch. Welt: z nach oben, das Bett liegt bei z = 0 (Wabentisch: seine
//! Unterseite), x nach rechts, y nach hinten.
use crate::flatkit::{area_of, circle, cut, filleted, rect, round_rect, soften, tidy_by, union, XY};
use crate::kit::{plate, Piece, Place, V3};
use crate::polyclip::Multi;
use std::f64::consts::PI;

pub const KINDS: [&str; 4] = ["cam", "wedge", "step", "pins"];

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub kind: String,
    /// wie viele Spanner und wie viele Anschläge
    pub n: usize,
    pub stops: usize,
    /// Ø des Lochs für die Schraube
    pub screw: f64,
    /// Spanner: Hub auf eine halbe Umdrehung, kleinster Halbmesser, Hebel, Lagen aufeinander
    pub stroke: f64,
    pub r: f64,
    pub lever: f64,
    pub layers: usize,
    /// Keile: Länge und Steigung 1 : `slope`
    pub len: f64,
    pub slope: f64,
    /// Pratze: Länge, höchstes Werkstück, Stufe
    pub reach: f64,
    pub high: f64,
    pub step: f64,
    /// Wabentisch: Weite der Waben, Höhe des Tischs, Dicke des Materials, so weit greift der Haken darüber
    pub cell: f64,
    pub bed: f64,
    pub sheet: f64,
    pub over: f64,
    pub t: f64,
    pub play: f64,
    pub tool: f64,
}
#[derive(Clone, Debug, Default)]
pub struct Clamps {
    pub pieces: Vec<Piece>,
    /// Beispiel für ein Werkstück: Rechteck, unten bei z, Dicke (nur Ansicht)
    pub work: Option<([f64; 4], f64, f64)>,
    /// Steigungswinkel des Spanners oder der Keile in Grad
    pub angle: f64,
    /// Weg: vom kleinsten zum größten Maß
    pub range: XY,
    /// Pratze: Lagen und Breite des Schlitzes
    pub plies: usize,
    pub slot: f64,
}
fn small<T>() -> Result<T, String> {
    Err("small".into())
}
/// Halbmesser des Spanners beim Winkel `a` (0 … π): gleichmäßig größer
fn rise(o: &Opts, a: f64) -> f64 {
    o.r + o.stroke * a / PI
}
/// Spanner mit Hebel, die Schraube bei (0, 0). Der Hebel zeigt nach unten (−y), die Spirale beginnt rechts und wird gegen den
/// Uhrzeiger größer
fn cam(o: &Opts) -> Result<Multi, String> {
    let big = o.r + o.stroke;
    let k = 180;
    let mut p: Vec<XY> = (0..=k).map(|i| PI * i as f64 / k as f64).map(|a| [rise(o, a) * a.cos(), rise(o, a) * a.sin()]).collect();
    // untere Hälfte: weich vom großen zum kleinen Halbmesser zurück
    p.extend((1..k).map(|i| i as f64 / k as f64).map(|s| { let (a, r) = (PI + PI * s, big - o.stroke * (1.0 - (PI * s).cos()) / 2.0); [r * a.cos(), r * a.sin()] }));
    let w = (0.62 * o.r).max(9.0).min(1.4 * o.r);
    let end = -(o.r + o.lever);
    let arm = area_of(filleted(&[([-w / 2.0, 0.0], 0.0), ([-w / 2.0, end], w / 2.0), ([w / 2.0, end], w / 2.0), ([w / 2.0, 0.0], 0.0)]));
    let knob = area_of(circle([0.0, end + 0.1 * w], 0.72 * w));
    let m = union(area_of(p), &[arm, knob])?;
    let ring = soften(&m[0][0], 0.0, (0.5 * o.r).max(o.tool / 2.0 + 0.1));
    plate(area_of(tidy_by(ring, 0.6)), &[area_of(circle([0.0; 2], o.screw / 2.0))])
}
/// am weitesten nach oben reicht der Spanner, um `a` gedreht (Bogenmaß, gegen den Uhrzeiger)
fn top(m: &Multi, a: f64) -> f64 {
    let (s, c) = a.sin_cos();
    m[0][0].iter().map(|q| q[0] * s + q[1] * c).fold(f64::MIN, f64::max)
}
fn spun(a: f64, at: V3) -> Place {
    let (s, c) = a.sin_cos();
    Place { o: at, u: [c, s, 0.0], v: [-s, c, 0.0] }
}

pub fn clamps(o: &Opts) -> Result<Clamps, String> {
    if !(o.t > 0.0) || o.n < 1 {
        return small();
    }
    match o.kind.as_str() {
        "wedge" => wedge(o),
        "step" => step(o),
        "pins" => pins(o),
        _ => cams(o),
    }
}
/// Anschlag: Leiste mit zwei Löchern, die Kante oben liegt am Werkstück
fn stop(o: &Opts, w: f64, d: f64) -> Result<Multi, String> {
    let x = w / 2.0 - (o.screw / 2.0 + (0.9 * o.t).max(6.0));
    plate(area_of(round_rect(-w / 2.0, 0.0, w / 2.0, d, 2.0)), &[-x, x].map(|x| area_of(circle([x, d / 2.0], o.screw / 2.0))))
}
fn cams(o: &Opts) -> Result<Clamps, String> {
    let web = (0.8 * o.t).max(4.0);
    if o.r < o.screw / 2.0 + web || o.stroke < 1.0 || o.lever < 1.5 * o.r || o.stroke > 0.5 * o.r {
        return small();
    }
    let (m, k) = (cam(o)?, o.layers.clamp(1, 3));
    let mut out = Clamps { angle: (o.stroke / PI / (o.r + o.stroke / 2.0)).atan().to_degrees(), range: [top(&m, PI / 2.0 - 0.05), top(&m, -PI / 2.0 + 0.05)], ..Default::default() };
    // zum Anschauen: Werkstück in der Mitte, die Spanner davor halb gedreht, die Anschläge dahinter
    let pitch = 2.0 * (o.r + o.stroke) + 34.0;
    let w = (o.n.max(o.stops) as f64 * pitch).max(140.0);
    let d = 0.55 * w;
    let x = |i: usize, n: usize| (i as f64 - (n - 1) as f64 / 2.0) * w / n as f64;
    let turn = -0.2;
    let far = top(&m, turn);
    out.work = Some(([-w / 2.0, 0.0, w / 2.0, d], 0.0, k as f64 * o.t));
    let lay = |z: usize| z as f64 * o.t;
    out.pieces.push(Piece::new("clpCam", m, (0..o.n).flat_map(|i| (0..k).map(move |z| (i, z))).map(|(i, z)| spun(turn, [x(i, o.n), -far - 0.05, lay(z)])).collect()));
    if o.stops > 0 {
        let sd = o.screw + 2.0 * web;
        let sw = (3.0 * sd).max(50.0).min(pitch - 6.0).max(2.0 * sd);
        out.pieces.push(Piece::new("clpStop", stop(o, sw, sd)?, (0..o.stops).flat_map(|i| (0..k).map(move |z| (i, z))).map(|(i, z)| Place::flat([x(i, o.stops), d + 0.05, lay(z)])).collect()));
    }
    Ok(out)
}
fn wedge(o: &Opts) -> Result<Clamps, String> {
    // dünnes Ende 9, dann 1 : slope dicker
    let thin = (1.5 * o.t).max(9.0);
    let l = o.len;
    let thick = thin + l / o.slope;
    let web = (0.8 * o.t).max(4.0);
    // sonst ist es ein Klotz und kein Keil
    if l < 40.0 || thick > 0.6 * l {
        return small();
    }
    let k = o.layers.clamp(1, 3);
    let one = area_of(filleted(&[([0.0, 0.0], 1.5), ([l, 0.0], 1.5), ([l, thin], 1.5), ([0.0, thick], 1.5)]));
    // Kerbe zum Anfassen am dicken Ende
    let one = cut(one, &[area_of(circle([0.16 * l, -0.02 * l], (0.16 * l).min(0.4 * thick)))])?;
    // zusammen sind beide so breit wie dick + dünn; ein Viertel verschoben sind sie schmaler oder breiter
    let slide = 0.45 * l;
    let both = thin + thick;
    let mut out = Clamps { angle: (1.0 / o.slope).atan().to_degrees(), range: [both - slide / o.slope, both + slide / o.slope], ..Default::default() };
    let pitch = l + 0.6 * l + 20.0;
    let n = o.n;
    let sd = o.screw + 2.0 * web;
    let sw = (0.75 * l).max(2.4 * sd);
    let w = (n as f64 * pitch).max(1.6 * l).max(o.stops as f64 * (sw + 8.0));
    let x = |i: usize, n: usize| (i as f64 - (n - 1) as f64 / 2.0) * w / n as f64;
    // etwas zusammengeschoben: der hintere Keil ist um `s` nach rechts versetzt
    let s = 0.15 * l;
    let wide = both + s / o.slope;
    let lay = |z: usize| z as f64 * o.t;
    let mut front = vec![];
    let mut back = vec![];
    let mut stops = vec![];
    for i in 0..n {
        for z in 0..k {
            // vorn: die gerade Seite zum Anschlag, hinten: die gerade Seite zum Werkstück
            let c = x(i, n) - l / 2.0;
            front.push(Place::flat([c - s / 2.0, -wide, lay(z)]));
            back.push(Place { o: [c + l + s / 2.0, 0.0, lay(z)], u: [-1.0, 0.0, 0.0], v: [0.0, -1.0, 0.0] });
            stops.push(Place::flat([x(i, n), -wide - sd - 0.05, lay(z)]));
        }
    }
    let d = 0.7 * l;
    out.work = Some(([-w / 2.0, 0.05, w / 2.0, d], 0.0, k as f64 * o.t));
    for i in 0..o.stops {
        for z in 0..k {
            stops.push(Place::flat([x(i, o.stops), d + 0.1, lay(z)]));
        }
    }
    front.extend(back);
    out.pieces.push(Piece::new("clpWedge", one, front));
    out.pieces.push(Piece::new("clpStop", stop(o, sw, sd)?, stops));
    Ok(out)
}
fn step(o: &Opts) -> Result<Clamps, String> {
    let (t, l) = (o.t, o.reach);
    // Lagen in der Mitte lassen den Schlitz frei: so viele, dass die Schraube hindurchpasst
    let mid = ((o.screw / t) - 1e-6).ceil().max(1.0) as usize;
    let plies = mid + 2;
    let s = o.step;
    let n = (o.high / s).ceil() as usize + 1;
    let bar = (0.2 * l).max(14.0);
    if s < 2.0 || l < 5.0 * o.screw + 20.0 || n > 60 || o.high < s {
        return small();
    }
    // --- Bock: eine Treppe mit Stufen `s` × `s`, hinten senkrecht; die niedrigste Stufe ist `s` hoch
    let base = n as f64 * s;
    let back = (0.6 * bar).max(12.0);
    let mut p: Vec<XY> = vec![[0.0, 0.0]];
    for i in 0..n {
        p.push([i as f64 * s, (i + 1) as f64 * s]);
        p.push([(i + 1) as f64 * s, (i + 1) as f64 * s]);
    }
    p.pop();
    p.push([base + back, base]);
    p.push([base + back, 0.0]);
    p.reverse();
    let block = area_of(p);
    // --- Pratze: Seite des Balkens, unten frei, nur Nase und Ende liegen auf
    let free = (0.12 * bar).max(1.5);
    let nose = 0.12 * l;
    let side = area_of(filleted(&[
        ([0.0, 0.0], 1.0), ([nose, 0.0], 1.0), ([nose + free, free], 2.0 * free), ([l - nose - free, free], 2.0 * free), ([l - nose, 0.0], 1.0), ([l, 0.0], 0.0), ([l, bar], 1.5), ([0.45 * l, bar], 0.2 * l), ([0.0, 0.55 * bar], 2.0),
    ]));
    // die Lagen dazwischen: vorn und hinten, dazwischen der Schlitz für die Schraube
    let (a, b) = (0.24 * l, 0.8 * l);
    let front = cut(side.clone(), &[rect(a, -5.0, 2.0 * l, 2.0 * bar)])?;
    let rear = cut(side.clone(), &[rect(-5.0, -5.0, b, 2.0 * bar)])?;
    let mut out = Clamps { plies, slot: mid as f64 * t, range: [s, n as f64 * s], ..Default::default() };
    // zum Anschauen: das Werkstück ist halb so dick wie möglich
    let i = (n / 2).max(1);
    let z = i as f64 * s;
    let wide = plies as f64 * t;
    let pitch = wide + 60.0;
    let y = |k: usize| (k as f64 - (o.n - 1) as f64 / 2.0) * pitch;
    let mut at = [vec![], vec![], vec![], vec![]];
    for k in 0..o.n {
        for j in 0..plies {
            let yy = y(k) - wide / 2.0 + (j + 1) as f64 * t;
            // das hintere Ende steht auf der Stufe `i`, an die nächste angelehnt
            at[0].push(Place::front([l - s + 0.05 - (i - 1) as f64 * s, yy, 0.0]));
            let q = Place::front([0.0, yy, z + 0.05]);
            if j == 0 || j == plies - 1 {
                at[1].push(q);
            } else {
                at[2].push(q);
                at[3].push(q);
            }
        }
    }
    out.work = Some(([-0.9 * l, y(0) - wide / 2.0 - 25.0, 0.1 * l, y(o.n - 1) + wide / 2.0 + 25.0], 0.0, z));
    for (name, area, at) in [("clpBlock", block, 0), ("clpSide", side, 1), ("clpNose", front, 2), ("clpEnd", rear, 3)].map(|(n, a, i)| (n, a, at[i].clone())) {
        out.pieces.push(Piece::new(name, area, at));
    }
    if out.pieces.iter().any(|p| p.area.len() != 1) {
        return small();
    }
    Ok(out)
}
fn pins(o: &Opts) -> Result<Clamps, String> {
    let (w, d) = (o.cell - o.play, (o.bed - 3.0).min(45.0));
    let head = (0.9 * w).max(6.0).max(0.35 * o.over);
    if w < 4.0 || d < 8.0 || o.over < 3.0 || o.sheet < 0.5 || o.t > o.cell {
        return small();
    }
    let h = d + o.sheet;
    // Schaft: unten schmaler, ein Schlitz macht ihn federnd, wenn genug Holz bleibt
    let slit = o.tool.max(1.0);
    let spring = w - slit > 5.0 && o.tool <= 0.3 * w;
    let tip = (0.1 * w).min(1.2);
    let foot = [([tip, 0.0], 0.8), ([w - tip, 0.0], 0.8), ([w, 0.3 * d], 2.0)];
    let split = |m: Multi| if spring { plate(m, &[area_of(filleted(&[([w / 2.0 - slit / 2.0, -5.0], 0.0), ([w / 2.0 + slit / 2.0, -5.0], 0.0), ([w / 2.0 + slit / 2.0, 0.72 * d], slit / 2.0 - 0.01), ([w / 2.0 - slit / 2.0, 0.72 * d], slit / 2.0 - 0.01)]))]) } else { Ok(m) };
    // --- Haken: greift nach rechts über das Material, die Unterseite steigt zur Spitze ein wenig an
    let r = o.tool / 2.0 + 0.01;
    let mut q: Vec<(XY, f64)> = foot.to_vec();
    q.extend([([w, h], r.min(1.5)), ([w + o.over, h + 0.06 * o.over], 1.2), ([w + o.over, h + 0.45 * head], 2.0), ([w * 0.8, h + head], 3.0), ([-0.25 * w, h + head], 3.0), ([-0.25 * w, d + 0.02], 1.0), ([0.0, d], 0.0), ([0.0, 0.3 * d], 2.0)]);
    let hook = split(area_of(filleted(&q)))?;
    // --- Stopper: nur eine Kante zum Anlegen, oben etwas breiter zum Greifen
    let mut q: Vec<(XY, f64)> = foot.to_vec();
    q.extend([([w, h], 1.0), ([w - 0.01, h + 0.3 * head], 1.0), ([0.9 * w, h + 1.1 * head], 2.5), ([-0.35 * w, h + 1.1 * head], 2.5), ([-0.35 * w, d + 0.02], 1.0), ([0.0, d], 0.0), ([0.0, 0.3 * d], 2.0)]);
    let peg = split(area_of(filleted(&q)))?;
    // zum Anschauen: Material auf dem Tisch, Haken links und Stopper hinten
    let wide = (o.n.max(o.stops) as f64 * 30.0).max(90.0);
    let mut out = Clamps { range: [0.0, d], ..Default::default() };
    let z = o.bed - d;
    let x = |i: usize, n: usize| (i as f64 - (n - 1) as f64 / 2.0) * wide / n as f64;
    out.work = Some(([0.05, -wide / 2.0, 1.3 * wide, wide / 2.0], o.bed, o.sheet - 0.05));
    out.pieces.push(Piece::new("clpHook", hook, (0..o.n).map(|i| Place::front([-w, x(i, o.n) + o.t / 2.0, z])).collect()));
    if o.stops > 0 {
        // die Kante zeigt nach vorn zum Material
        out.pieces.push(Piece::new("clpPeg", peg, (0..o.stops).map(|i| Place { o: [0.65 * wide + x(i, o.stops) + o.t / 2.0, wide / 2.0 + w + 0.05, z], u: [0.0, -1.0, 0.0], v: [0.0, 0.0, 1.0] }).collect()));
    }
    if out.pieces.iter().any(|p| p.area.len() != 1) {
        return small();
    }
    Ok(out)
}

pub fn preset(kind: &str) -> Opts {
    let (n, stops, t) = match kind {
        "pins" => (4, 4, 4.0),
        "wedge" => (1, 2, 9.0),
        "step" => (2, 0, 6.0),
        _ => (2, 2, 9.0),
    };
    Opts { kind: kind.into(), n, stops, screw: if kind == "step" { 8.5 } else { 6.5 }, stroke: 5.0, r: 18.0, lever: 60.0, layers: 1, len: 110.0, slope: 8.0, reach: 100.0, high: 30.0, step: 5.0, cell: 9.0, bed: 22.0, sheet: 3.0, over: 14.0, t, play: 0.3, tool: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{sheet, thinnest};
    use crate::kit::clash;

    #[test]
    fn every_clamp_holds() {
        for kind in KINDS {
            let d = preset(kind);
            for (i, tool) in [0.0, 0.0, 3.0, 2.0, 6.0].into_iter().enumerate() {
                let o = Opts { tool, n: 1 + i % 4, stops: i % 3, layers: 1 + i % 3, t: d.t + [0.0, -1.0, 1.0, 2.0, 3.0][i] * 0.5, stroke: 3.0 + i as f64, step: 4.0 + i as f64, ..d.clone() };
                let name = format!("{kind} {i}");
                let m = clamps(&o).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(clash(&m.pieces, o.t, 0.03), None, "{name}");
                for p in &m.pieces {
                    let th = thinnest(&p.area).unwrap_or((99.0, [0.0; 2]));
                    assert!(p.area.len() == 1 && th.0 > 2.4, "{name} {}: {th:?}", p.name);
                }
            }
        }
    }
    #[test]
    fn sizes_by_hand() {
        // Hub 5 auf eine halbe Umdrehung bei Halbmesser 18 bis 23: tan = 5 / (π · 20,5) = 0,0776 → 4,44°
        let m = clamps(&preset("cam")).unwrap();
        assert!((m.angle - 4.44).abs() < 0.01, "{}", m.angle);
        // der Spanner drückt von fast 18 bis fast 23
        assert!((m.range[0] - 18.0).abs() < 0.4 && (m.range[1] - 23.0).abs() < 0.4, "{:?}", m.range);
        // er wird beim Drehen im Uhrzeiger immer größer
        let c = &m.pieces[0].area;
        let mut last = 0.0;
        for i in 0..=30 {
            let h = top(c, PI / 2.0 - 0.1 - (PI - 0.2) * i as f64 / 30.0);
            assert!(h > last, "{i}: {h}");
            last = h;
        }
        // Keile 110 lang, 1 : 8: 13,5 und 27,25 dick, zusammen 40,75; ±49,5 verschoben: ±6,19
        let m = clamps(&preset("wedge")).unwrap();
        assert!((m.range[0] - 34.56).abs() < 0.01 && (m.range[1] - 46.94).abs() < 0.01 && (m.angle - 7.125).abs() < 0.01, "{:?}", m.range);
        // Pratze für M8 aus 6 mm: zwei Lagen in der Mitte = 12 mm Schlitz, vier Lagen im Ganzen; 30 hoch: 7 Stufen zu 5
        let m = clamps(&preset("step")).unwrap();
        assert_eq!((m.plies, m.slot, m.range), (4, 12.0, [5.0, 35.0]));
        assert_eq!(m.pieces.iter().map(|p| p.at.len()).collect::<Vec<_>>(), [8, 4, 4, 4]);
        // Haken: unter der Nase ist genau das Material
        let m = clamps(&preset("pins")).unwrap();
        let b = crate::flatkit::span(&m.pieces[0].area);
        assert!((b[2] - 8.7 - 14.0).abs() < 0.3 && m.pieces.len() == 2, "{b:?}");
        assert!(clamps(&Opts { r: 6.0, ..preset("cam") }).is_err() && clamps(&Opts { bed: 8.0, ..preset("pins") }).is_err());
    }

    #[test]
    #[ignore = "zeichnet alle Teile zum Anschauen"]
    fn draw() {
        let mut l = vec![];
        for k in KINDS {
            l.extend(clamps(&preset(k)).unwrap().pieces);
        }
        sheet("look.svg", &l.into_iter().map(|p| (p.area, p.marks)).collect::<Vec<_>>());
    }
}
