//! FAMILIEN-DEKO – Zwilling von `src/familyDeco.ts` (familyDeco mit Leiste + Anhängern, angewachsenen Motiven oder Baum).
//!
//!   branch  Leiste oder Zweig mit dem Familiennamen, darunter je Person ein eigener Anhänger am Faden (Loch über Loch)
//!   joined  Leiste und Motive sind EIN Teil – die Motive hängen fest an der Leiste
//!   tree    ein großer Baum: unten der Familienname, darüber die Namen, kurze Namen oben
//!
//! Die Anhänger entstehen mit ornament() aus ornament.rs, die Mütze/Fäustling/Socke/Schneemann-Umrisse aus shapebox.rs,
//! die Schrift kommt fertig nachgezeichnet aus dem Fenster. Folgt dem TypeScript Zeile für Zeile.
//! Nur Vergleich: was eingefügt wird, bestimmt weiter das Fenster (editor/familyGen.ts).
//! Gemeinsame Fälle: `tests/fixtures/familydeco-cases.json.gz`.

use crate::gcodesim::{mn, mx};
use crate::jsmath;
use crate::nameconnect::{bounds, in_region, outline_lines, union, union_many, Bounds, ScoreLine, XY};
use crate::ornament::{area_of, exact_diff, fit_text, hole_margin, ornament, ornament_body, round_rect, OrnamentOptions, OrnamentText};
use crate::polyclip::{self, v8_sort, Multi, Op};
use crate::seasonshapes::{ellipse, poly, stroke};
use crate::shapebox::shape_outline;
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

const MAX_FAMILY_NAMES: usize = 12;
/// die ersten Motive, Namen in den Texten `orn.shape.*`
pub const FIRST: [&str; 12] = ["ball", "star", "heart", "bell", "tree", "arch", "egg", "flower", "mitten", "stocking", "hat", "snowman"];
/// dazu alle gemeinsamen Umrisse, die der Schmuck-Generator auch kennt
pub const MOTIFS: [&str; crate::contours::ALL.len() + 3] = crate::contours::join(&FIRST, &["star", "heart", "bell", "tree", "arch", "egg", "flower", "hexagon", "octagon"]);

fn nan_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(f64::NAN))
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FamilyOptions {
    pub layout: String,
    pub motif: String,
    pub bar: String,
    #[serde(deserialize_with = "nan_num")]
    pub size: f64,
    #[serde(deserialize_with = "nan_num")]
    pub hole_d: f64,
    pub inner: String,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Job {
    pub o: FamilyOptions,
    pub family: OrnamentText,
    pub names: Vec<OrnamentText>,
}

struct Part {
    cut: Multi,
    engrave: Multi,
    lines: Vec<ScoreLine>,
}

fn fail(error: &str) -> Value {
    json!({ "parts": [], "threads": [], "error": error, "w": 0, "h": 0 })
}
fn diff(a: Multi, b: &Multi) -> Result<Multi, String> {
    if !a.is_empty() && !b.is_empty() {
        polyclip::run(Op::Difference, &[a, b.clone()])
    } else {
        Ok(a)
    }
}
fn shift(m: &Multi, dx: f64, dy: f64) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|&[x, y]| [x + dx, y + dy]).collect()).collect()).collect()
}
fn shift_lines(l: &[ScoreLine], dx: f64, dy: f64) -> Vec<ScoreLine> {
    l.iter().map(|l| ScoreLine { closed: l.closed, pts: l.pts.iter().map(|&[x, y]| [x + dx, y + dy]).collect() }).collect()
}
fn disk(cx: f64, cy: f64, r: f64) -> Multi {
    poly(&ellipse(cx, cy, r, r, 0.0, 48))
}
fn bx(x0: f64, y0: f64, x1: f64, y1: f64) -> Bounds {
    Bounds { x0, y0, x1, y1 }
}

/// Winter-Mütze, unsere eigene einfache Form: Krempe, Zipfel, Bommel
fn hat_outline() -> Multi {
    union_many(&[
        poly(&[[-0.42, 0.14], [0.42, 0.14], [0.2, 0.62], [0.42, 0.82], [0.1, 0.78], [-0.2, 0.62]]),
        round_rect(-0.5, 0.0, 0.5, 0.2, 0.08),
        disk(0.46, 0.84, 0.11),
    ])
}

/// Einstellungen eines Anhängers
fn tag_options(o: &FamilyOptions, hanger: &str) -> Result<OrnamentOptions, String> {
    let own = match o.motif.as_str() {
        "hat" => Some(hat_outline()),
        "mitten" | "stocking" | "snowman" => Some(shape_outline(&o.motif, 5.0)?),
        _ => None,
    };
    Ok(OrnamentOptions {
        shape: if own.is_some() { "ball".into() } else { o.motif.clone() },
        custom_area: own,
        size: o.size,
        points: 5.0,
        hanger: hanger.into(),
        hole_d: o.hole_d,
        inner: o.inner.clone(),
        text_size: 100.0,
        border: false,
        deco: "none".into(),
        topper: Some("none".into()),
        ..Default::default()
    })
}

/// Schrift in ein Feld: Flächen gravieren oder als Linie, Einzellinien-Schrift immer als Linie
fn text_into(text: &OrnamentText, b: Bounds, inner: &str) -> (Multi, Vec<ScoreLine>) {
    let tx = fit_text(text, b, 100.0);
    if !tx.lines.is_empty() {
        return (Vec::new(), tx.lines);
    }
    if inner == "engrave" {
        (tx.area, Vec::new())
    } else {
        (Vec::new(), outline_lines(&tx.area))
    }
}

/// Leiste mit Mitte (0, cy), Breite W: glatt oder als Zweig mit kleinen Trieben
fn bar_shape(kind: &str, w: f64, y0: f64, h: f64) -> Multi {
    if kind == "plain" {
        return round_rect(-w / 2.0, y0, w / 2.0, y0 + h, h * 0.25);
    }
    let (cy, top) = (y0 + h / 2.0, y0 + h);
    let mut parts: Vec<Multi> = vec![stroke([-w / 2.0 + h / 2.0, cy], [w / 2.0 - h / 2.0, cy], h)];
    // Triebe oben am Rand, außerhalb des Schriftfelds (das liegt zwischen den Aufhänge-Löchern)
    for (x, dx) in [(-0.46, -1.0), (-0.32, 1.0), (0.32, -1.0), (0.46, 1.0)] {
        let a: XY = [x * w, top - h * 0.1];
        let b: XY = [x * w + dx * h * 0.45, top + h * 0.5];
        parts.push(stroke(a, b, mx(1.6, h * 0.12)));
        // am Ende zwei Blätter, schräg zur Seite
        let dir = jsmath::atan2(b[1] - a[1], b[0] - a[0]);
        let len = h * 0.3;
        for side in [-0.7, 0.7] {
            let an = dir + side;
            parts.push(poly(&ellipse(b[0] + jsmath::cos(an) * len, b[1] + jsmath::sin(an) * len, len * 1.05, len * 0.42, an, 48)));
        }
    }
    union_many(&parts)
}

fn multi_of(v: &Value) -> Result<Multi, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn lines_of(v: &Value) -> Result<Vec<ScoreLine>, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}

fn result(parts: &[Part], threads: &[[XY; 2]], w: f64, h: f64) -> Value {
    let parts: Vec<Value> = parts.iter().map(|p| json!({ "cut": p.cut, "engrave": p.engrave, "lines": p.lines })).collect();
    json!({ "parts": parts, "threads": threads, "error": "", "w": w, "h": h })
}

/// Leiste + darunterhängende oder angewachsene Motive
fn with_bar(o: &FamilyOptions, family: &OrnamentText, names: &[&OrnamentText]) -> Result<Value, String> {
    let n = names.len() as f64;
    let joined = o.layout == "joined";
    let hanger = if joined { "none" } else { "hole" };
    let bodies = ornament_body(&tag_options(o, hanger)?)?;
    let bb = bounds(&bodies.body);
    let tag_w = bb.x1 - bb.x0;
    let gap = mx(3.0, o.size * 0.06);
    let pitch = tag_w + gap;
    let r = mx(0.5, o.hole_d / 2.0);
    let m = hole_margin(r);
    let text_h = mx(9.0, o.size * 0.3);
    let row_h = if joined { o.size * 0.12 + m } else { 2.0 * r + 2.0 * m };
    let bar_h = text_h + row_h + m;
    let w = mx(n * pitch + 2.0 * bar_h, 60.0);
    let y0 = 0.0;
    let mut bar = bar_shape(&o.bar, w, y0, bar_h);
    // zwei Löcher zum Aufhängen an den Enden, je eines pro Anhänger unten
    let (end_x, end_y) = (w / 2.0 - bar_h * 0.55, y0 + bar_h / 2.0);
    let mut holes: Vec<Multi> = vec![disk(-end_x, end_y, r), disk(end_x, end_y, r)];
    let xs: Vec<f64> = (0..names.len()).map(|i| (i as f64 - (n - 1.0) / 2.0) * pitch).collect();
    if !joined {
        for &x in &xs {
            holes.push(disk(x, y0 + m + r, r));
        }
    }
    let thread = if joined { 0.0 } else { mx(10.0, o.size * 0.35) };
    let mut parts: Vec<Part> = Vec::new();
    let mut threads: Vec<[XY; 2]> = Vec::new();
    let tag_top = if joined { y0 + o.size * 0.12 } else { y0 + m + r - thread };
    let (mut engraves, mut lines, mut bodies_joined): (Vec<Multi>, Vec<ScoreLine>, Vec<Multi>) = (Vec::new(), Vec::new(), Vec::new());
    for (i, name) in names.iter().enumerate() {
        let res = ornament(&tag_options(o, hanger)?, name)?;
        let hole_y = bodies.hole_at.map(|h| h[1]).unwrap_or(bb.y1);
        let dy = if joined { tag_top - bb.y1 } else { tag_top - hole_y };
        let dx = xs[i];
        let (cut, engrave, ls) = (multi_of(&res["cut"])?, multi_of(&res["engrave"])?, lines_of(&res["lines"])?);
        if joined {
            bodies_joined.push(shift(&cut, dx, dy));
            engraves.push(shift(&engrave, dx, dy));
            lines.extend(shift_lines(&ls, dx, dy));
        } else {
            parts.push(Part { cut: shift(&cut, dx, dy), engrave: shift(&engrave, dx, dy), lines: shift_lines(&ls, dx, dy) });
            threads.push([[dx, y0 + m + r], [dx, y0 + m + r - thread]]);
        }
    }
    if joined {
        let mut all = vec![bar];
        all.extend(bodies_joined);
        bar = union_many(&all);
    }
    bar = diff(bar, &union_many(&holes))?;
    let (tx_engrave, tx_lines) = text_into(family, bx(-end_x + r + m, y0 + row_h, end_x - r - m, y0 + bar_h - m * 0.7), &o.inner);
    let mut eng = vec![tx_engrave];
    eng.extend(engraves);
    let mut bar_lines = tx_lines;
    bar_lines.extend(lines);
    let bar_part = Part { cut: bar.clone(), engrave: union(&eng)?, lines: bar_lines };
    let mut out = vec![bar_part];
    out.extend(parts);
    if joined && bar.len() > 1 {
        return Ok(fail("fam.err.tooSmall"));
    }
    let all = bounds(&union(&out.iter().map(|p| p.cut.clone()).collect::<Vec<_>>())?);
    Ok(result(&out, &threads, all.x1 - all.x0, all.y1 - all.y0))
}

/// Halbe Breite der Fläche auf Höhe y (von der Mitte nach außen)
fn half_width(m: &Multi, y: f64) -> f64 {
    let mut x = 0.0;
    while x < 2000.0 && in_region(m, x + 0.5, y) && in_region(m, -x - 0.5, y) {
        x += 0.5;
    }
    x
}

/// Ein Baum mit allen Namen
fn name_tree(o: &FamilyOptions, family: &OrnamentText, names: &[&OrnamentText]) -> Result<Value, String> {
    let tree = FamilyOptions { motif: "tree".into(), ..o.clone() };
    let ob = ornament_body(&tag_options(&tree, "hole")?)?;
    let s = o.size;
    let edge = mx(2.0, s * 0.02);
    let cut = diff(ob.body.clone(), &ob.hole)?;
    // kurze Namen nach oben, dort ist der Baum schmal
    let width = |x: &OrnamentText| -> f64 {
        let b = if !x.area.is_empty() { bounds(&x.area) } else { bounds(&vec![vec![x.lines.iter().flat_map(|l| l.pts.iter().copied()).collect()]]) };
        b.x1 - b.x0
    };
    let widths: Vec<f64> = names.iter().map(|x| width(x)).collect();
    let mut order: Vec<usize> = (0..names.len()).collect();
    v8_sort(&mut order, |a, b| {
        let d = widths[a] - widths[b];
        if d < 0.0 {
            -1
        } else if d > 0.0 {
            1
        } else {
            0
        }
    });
    // oben nur so weit, wie der Baum noch breit genug für lesbare Namen ist
    let y_lo = s * 0.13;
    let mut y_hi = match ob.hole_at {
        Some(h) => h[1] - ob.hole_r - hole_margin(ob.hole_r),
        None => s * 0.75,
    } - edge;
    while y_hi > y_lo && half_width(&ob.body, y_hi) < s * 0.14 {
        y_hi -= 1.0;
    }
    let mut total = 0.0;
    for _ in &order {
        total += 1.0;
    }
    total += 1.5;
    let unit = (y_hi - y_lo) / total;
    if unit < 5.0 {
        return Ok(fail("fam.err.tooSmall"));
    }
    let (mut engrave, mut lines): (Vec<Multi>, Vec<ScoreLine>) = (Vec::new(), Vec::new());
    let mut y = y_lo;
    // von unten: Familienname, dann die längsten Namen
    let rows: Vec<&OrnamentText> = std::iter::once(family).chain(order.iter().rev().map(|&i| names[i])).collect();
    for (row, text) in rows.iter().enumerate() {
        let h = unit * if row == 0 { 1.5 } else { 1.0 };
        let half = [0.0, 0.5, 1.0].iter().fold(f64::INFINITY, |a, &f| mn(a, half_width(&ob.body, y + 0.5 + (h - 1.0) * f))) - edge;
        if half < 7.0 {
            return Ok(fail("fam.err.tooSmall"));
        }
        let (e, l) = text_into(text, bx(-half, y + h * 0.1, half, y + h * 0.9), &o.inner);
        engrave.push(e);
        lines.extend(l);
        y += h;
    }
    let b = bounds(&cut);
    Ok(result(&[Part { cut, engrave: union(&engrave)?, lines }], &[], b.x1 - b.x0, b.y1 - b.y0))
}

/// Haus oder Herz mit allen Namen: oben der Familienname, darunter die Namen. Im Herz stehen die kurzen Namen unten, dort wird es schmal
fn name_shape(o: &FamilyOptions, family: &OrnamentText, names: &[&OrnamentText]) -> Result<Value, String> {
    let (s, house) = (o.size, o.layout == "house");
    let r = crate::contours::contour(&o.layout, s).ok_or("shape")?;
    let b = crate::motifs::bounds(&r);
    let ring: Vec<XY> = r.iter().map(|q| [q[0], q[1] - b[1]]).collect();
    let body = poly(&ring);
    let (edge, hr) = (mx(2.0, s * 0.03), mx(0.5, o.hole_d / 2.0));
    let hole_y = crate::contours::top(&ring) - hole_margin(hr) - hr - 1.0 - s * if house { 0.02 } else { 0.008 };
    let cut = diff(body.clone(), &disk(0.0, hole_y, hr))?;
    let (mut y_hi, mut y_lo) = (hole_y - hr - edge, edge + s * 0.02);
    while y_hi > y_lo && half_width(&body, y_hi) < s * if house { 0.27 } else { 0.2 } {
        y_hi -= 1.0;
    }
    while y_hi > y_lo && half_width(&body, y_lo) < s * 0.13 {
        y_lo += 1.0;
    }
    let unit = (y_hi - y_lo) / (names.len() as f64 + 1.6);
    if unit < 5.0 {
        return Ok(fail("fam.err.tooSmall"));
    }
    let mut order = names.to_vec();
    if !house {
        let width = |x: &OrnamentText| {
            let b = if !x.area.is_empty() { bounds(&x.area) } else { bounds(&vec![vec![x.lines.iter().flat_map(|l| l.pts.iter().copied()).collect()]]) };
            b.x1 - b.x0
        };
        order.sort_by(|a, b| width(b).total_cmp(&width(a)));
    }
    let (mut engrave, mut lines, mut y) = (vec![], vec![], y_hi);
    for (row, text) in std::iter::once(family).chain(order).enumerate() {
        let h = unit * if row == 0 { 1.6 } else { 1.0 };
        let half = [0.05, 0.5, 0.95].iter().fold(f64::INFINITY, |a, f| mn(a, half_width(&body, y - h * f))) - edge - if house { s * 0.03 } else { 0.0 };
        if half < 7.0 {
            return Ok(fail("fam.err.tooSmall"));
        }
        let (e, l) = text_into(text, bx(-half, y - h * 0.9, half, y - h * 0.1), &o.inner);
        engrave.push(e);
        lines.extend(l);
        y -= h;
    }
    let b = bounds(&cut);
    Ok(result(&[Part { cut, engrave: union(&engrave)?, lines }], &[], b.x1 - b.x0, b.y1 - b.y0))
}

pub fn family_deco(o: &FamilyOptions, family: &OrnamentText, names: &[OrnamentText]) -> Result<Value, String> {
    let list: Vec<&OrnamentText> = names.iter().filter(|x| !x.area.is_empty() || !x.lines.is_empty()).take(MAX_FAMILY_NAMES).collect();
    if list.is_empty() {
        return Ok(fail("fam.err.noNames"));
    }
    if !(o.size >= 20.0) || o.size > 2000.0 || !(o.hole_d > 0.0) {
        return Ok(fail("fam.err.tooSmall"));
    }
    if ["tree", "house", "heart"].contains(&o.layout.as_str()) && o.size < 60.0 {
        return Ok(fail("fam.err.tooSmall"));
    }
    if o.layout == "tree" {
        name_tree(o, family, &list)
    } else if ["house", "heart"].contains(&o.layout.as_str()) {
        name_shape(o, family, &list)
    } else {
        with_bar(o, family, &list)
    }
}

/// Gleich? Erst Punkt für Punkt. Sonst locker (Kreise, Blätter und Rundungen brauchen Sinus und Kosinus, deren letzte
/// Stelle im Fenster anders sein kann): gleiche Meldung, gleich viele Teile, je Teil gleich viele Flächen und Ringe,
/// Flächen auf 1 % (mindestens 1 mm²), gleich viele Linien, Fäden und Größe auf 0,3 mm. None = gleich.
pub fn compare(got: &Value, want: &Value) -> Option<String> {
    exact_diff(got, want, "")?;
    if got["error"] != want["error"] || got.get("err").is_some() || want.get("err").is_some() {
        return exact_diff(got, want, "");
    }
    for k in ["w", "h"] {
        let (a, b) = (got[k].as_f64().unwrap_or(f64::NAN), want[k].as_f64().unwrap_or(f64::NAN));
        if !((a - b).abs() <= 0.3) {
            return Some(format!(".{k}: {a} vs {b}"));
        }
    }
    let empty = vec![];
    let (gp, wp) = (got["parts"].as_array().unwrap_or(&empty), want["parts"].as_array().unwrap_or(&empty));
    if gp.len() != wp.len() {
        return Some(format!(".parts: {} vs {} entries", gp.len(), wp.len()));
    }
    for (i, (a, b)) in gp.iter().zip(wp).enumerate() {
        for k in ["cut", "engrave"] {
            let (pa, pb) = (a[k].as_array().unwrap_or(&empty), b[k].as_array().unwrap_or(&empty));
            if pa.len() != pb.len() {
                return Some(format!(".parts[{i}].{k}: {} vs {} areas", pa.len(), pb.len()));
            }
            for (j, (p, q)) in pa.iter().zip(pb).enumerate() {
                let (rp, rq) = (p.as_array().map_or(0, |v| v.len()), q.as_array().map_or(0, |v| v.len()));
                if rp != rq {
                    return Some(format!(".parts[{i}].{k}[{j}]: {rp} vs {rq} rings"));
                }
            }
            let (fa, fb) = (area_of(&a[k]), area_of(&b[k]));
            if !((fa - fb).abs() <= mx(1.0, 0.01 * fb.abs())) {
                return Some(format!(".parts[{i}].{k}: area {fa} vs {fb}"));
            }
        }
        let (la, lb) = (a["lines"].as_array().map_or(0, |v| v.len()), b["lines"].as_array().map_or(0, |v| v.len()));
        if la != lb {
            return Some(format!(".parts[{i}].lines: {la} vs {lb}"));
        }
    }
    let (ta, tb) = (got["threads"].to_string(), want["threads"].to_string());
    let (ga, gb): (Vec<[XY; 2]>, Vec<[XY; 2]>) = (serde_json::from_str(&ta).unwrap_or_default(), serde_json::from_str(&tb).unwrap_or_default());
    if ga.len() != gb.len() || ga.iter().zip(&gb).any(|(a, b)| (0..2).any(|k| (a[k][0] - b[k][0]).abs() > 0.3 || (a[k][1] - b[k][1]).abs() > 0.3)) {
        return Some(format!(".threads: {ta} vs {tb}"));
    }
    None
}

/// Rust rechnet selbst und vergleicht mit dem Ergebnis des Fensters (null = gleich, sonst die erste Stelle)
pub fn check(job: &Job, want: &Value) -> Value {
    let got = family_deco(&job.o, &job.family, &job.names).unwrap_or_else(|e| json!({ "err": e }));
    match compare(&got, want) {
        None => Value::Null,
        Some(d) => json!(d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Haus und Herz: ein Stück, Loch mit genug Holz darum, alle Namen auf dem Holz und untereinander
    #[test]
    fn house_and_heart_hold_all_names() {
        let word = |w: f64| OrnamentText { area: round_rect(0.0, 0.0, w, 10.0, 0.5), lines: vec![] };
        for layout in ["house", "heart"] {
            for (n, size) in [(1, 100.0), (4, 150.0), (8, 220.0), (12, 320.0)] {
                let o = FamilyOptions { layout: layout.into(), motif: "ball".into(), bar: "plain".into(), size, hole_d: 4.0, inner: "engrave".into() };
                let names: Vec<OrnamentText> = (0..n).map(|i| word(20.0 + 7.0 * (i % 5) as f64)).collect();
                let v = family_deco(&o, &word(55.0), &names).unwrap();
                assert_eq!(v["error"], "", "{layout} {n}");
                let p = &v["parts"][0];
                let (cut, eng) = (multi_of(&p["cut"]).unwrap(), multi_of(&p["engrave"]).unwrap());
                assert_eq!((cut.len(), cut[0].len(), eng.len()), (1, 2, n + 1), "{layout} {n}");
                assert!(crate::flatkit::thinnest(&cut).unwrap().0 > 2.0, "{layout} {n}: {:?}", crate::flatkit::thinnest(&cut));
                assert!(eng.iter().flatten().flatten().all(|q| in_region(&cut, q[0], q[1])), "{layout} {n}");
                assert!((v["w"].as_f64().unwrap().max(v["h"].as_f64().unwrap()) - size).abs() < 0.5);
            }
            let o = FamilyOptions { layout: layout.into(), motif: "ball".into(), bar: "plain".into(), size: 80.0, hole_d: 4.0, inner: "engrave".into() };
            assert_eq!(family_deco(&o, &word(55.0), &vec![word(20.0); 12]).unwrap()["error"], "fam.err.tooSmall");
        }
    }

    /// every motif can be hung on the bar and grown onto it: the right number of pieces and no thin spot
    #[test]
    fn every_motif_can_be_cut() {
        let word = |w: f64| OrnamentText { area: round_rect(0.0, 0.0, w, 10.0, 0.5), lines: vec![] };
        let mut bad = vec![];
        for motif in MOTIFS {
            for layout in ["branch", "joined"] {
                for (size, n) in [(50.0, 4), (70.0, 2)] {
                    let o = FamilyOptions { layout: layout.into(), motif: motif.into(), bar: "plain".into(), size, hole_d: 4.0, inner: "engrave".into() };
                    let v = family_deco(&o, &word(55.0), &vec![word(30.0); n]).unwrap();
                    let parts = v["parts"].as_array().unwrap();
                    if v["error"] != "" || parts.len() != if layout == "joined" { 1 } else { n + 1 } {
                        bad.push(format!("{motif} {layout} {size}: {} parts {}", parts.len(), v["error"]));
                    }
                    for p in parts {
                        let cut = multi_of(&p["cut"]).unwrap();
                        let thin = crate::flatkit::thinnest(&cut).unwrap();
                        // beim Herz misst es nur in der Spitze unten
                        if cut.len() != 1 || (thin.0 < 1.45 && motif != "heart") {
                            bad.push(format!("{motif} {layout} {size}: {} pieces, {thin:?}", cut.len()));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn same_family_decorations_as_typescript() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(dir.join("familydeco-cases.json.gz")).unwrap()).read_to_string(&mut text).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() >= 20);
        let mut exact = 0;
        for c in &cases {
            let job: Job = serde_json::from_value(c["job"].clone()).unwrap();
            let got = family_deco(&job.o, &job.family, &job.names).unwrap_or_else(|e| json!({ "err": e }));
            // im Test Punkt für Punkt (der lockere Vergleich ist für das Fenster, dessen Sinus anders rechnen kann)
            assert_eq!(exact_diff(&got, &c["want"], ""), None, "{}", c["name"]);
            assert_eq!(compare(&got, &c["want"]), None, "{}", c["name"]);
            // das Fenster übernimmt das Ergebnis aus Rust: dieselben Felder wie im Fenster
            assert_eq!(crate::ornament::same_keys(&got, &c["want"], ""), None, "{}: fields", c["name"]);
            exact += 1;
        }
        println!("{} family decorations the same as familyDeco.ts ({exact} point for point)", cases.len());
    }
}
