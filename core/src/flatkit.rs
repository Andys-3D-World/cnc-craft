//! KLEINE HELFER FÜR GENERATOREN AUS PLATTEN: Rechteck, Kreis, runde Ecken, Schlitze mit Platz für runde Fräser und
//! Flächen verbinden oder ausschneiden. Maße in mm, Y nach oben, Ringe geschlossen (erster Punkt = letzter).
use crate::polyclip::{self, Multi, Op};
use crate::polyoffset::{offset_polygon, polygon_area};
use std::f64::consts::PI;

pub type XY = [f64; 2];

pub fn closed(mut r: Vec<XY>) -> Vec<XY> {
    if let Some(f) = r.first().copied().filter(|f| r.last() != Some(f)) {
        r.push(f);
    }
    r
}
pub fn area_of(r: Vec<XY>) -> Multi {
    vec![vec![closed(r)]]
}
pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Multi {
    area_of(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}
/// Punkte eines vollen Kreises: so viele, dass die Ecken höchstens 0,01 mm vom Bogen weg sind
pub fn steps(r: f64) -> usize {
    ((PI / (1.0 - 0.01 / r.max(0.1)).clamp(-1.0, 1.0).acos()).ceil() as usize).clamp(16, 360)
}
pub fn circle(c: XY, r: f64) -> Vec<XY> {
    let n = steps(r).div_ceil(4) * 4;
    (0..n).map(|i| 2.0 * PI * i as f64 / n as f64).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}
/// Rechteck mit runden Ecken (gegen den Uhrzeiger)
pub fn round_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> Vec<XY> {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    if r < 1e-6 {
        return vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    }
    let n = steps(r).div_ceil(4);
    let mut out: Vec<XY> = vec![];
    for (k, c) in [[x1 - r, y0 + r], [x1 - r, y1 - r], [x0 + r, y1 - r], [x0 + r, y0 + r]].into_iter().enumerate() {
        out.extend((0..=n).map(|i| (k as f64 - 1.0 + i as f64 / n as f64) * PI / 2.0).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]));
    }
    // bei einem Halbkreis fallen Anfang und Ende zweier Bögen zusammen
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9);
    if out.len() > 1 && (out[0][0] - out[out.len() - 1][0]).hypot(out[0][1] - out[out.len() - 1][1]) < 1e-9 {
        out.pop();
    }
    out
}
/// Rechteck-Loch; mit `tool` (Fräser-Ø) reicht in jede Ecke mit `true` ein Kreis bis genau in die Ecke.
/// Ecken: unten links, unten rechts, oben rechts, oben links. Passt der Fräser nicht hinein, bleibt es ein Rechteck
pub fn slot(x0: f64, y0: f64, x1: f64, y1: f64, tool: f64, bones: [bool; 4]) -> Vec<XY> {
    let (w, h, r) = (x1 - x0, y1 - y0, tool / 2.0);
    let corner = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    if r <= 0.0 || tool > w.min(h) + 1e-6 {
        return corner.to_vec();
    }
    let a = r * std::f64::consts::FRAC_1_SQRT_2;
    // so weit läuft der Bogen neben der Ecke: 90°, auf einer kurzen Seite nur bis zu deren Mitte
    let part = |len: f64| if len >= 4.0 * a { PI / 2.0 } else { PI / 4.0 + ((len / 2.0 - a) / r).clamp(-1.0, 1.0).asin() };
    let n = steps(r).div_ceil(4).max(5);
    let mut out: Vec<XY> = vec![];
    for (k, q) in corner.iter().enumerate() {
        if !bones[k] {
            out.push(*q);
            continue;
        }
        let mid = PI * 1.25 + k as f64 * PI / 2.0;
        let c = [q[0] - (r * mid.cos()), q[1] - (r * mid.sin())];
        // vor der Ecke liegt die Seite davor (bei Ecke 0 die linke), danach die nächste
        let (before, after) = if k % 2 == 0 { (part(h), part(w)) } else { (part(w), part(h)) };
        for i in 0..=2 * n {
            let t = if i <= n { mid - before * (n - i) as f64 / n as f64 } else { mid + after * (i - n) as f64 / n as f64 };
            out.push([c[0] + r * t.cos(), c[1] + r * t.sin()]);
        }
    }
    let same = |a: &XY, b: &XY| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
    out.dedup_by(|a, b| same(a, b));
    if out.len() > 1 && same(&out[0], &out[out.len() - 1]) {
        out.pop();
    }
    out
}
/// Ecken runden: nach außen stehende mit `out`, nach innen zeigende mit `inner`. Das größte Stück bleibt
pub fn soften(ring: &[XY], out: f64, inner: f64) -> Vec<XY> {
    let mut p = ring.to_vec();
    if p.len() > 1 && p[0] == p[p.len() - 1] {
        p.pop();
    }
    let mut step = |d: f64| {
        if d != 0.0 {
            if let Some(b) = offset_polygon(&p, d, 0.005).into_iter().max_by(|a, b| polygon_area(a).abs().total_cmp(&polygon_area(b).abs())) {
                p = b;
            }
        }
    };
    step(-out);
    step(out + inner);
    step(-inner);
    crate::polyoffset::simplify_polygon(&p, 0.003)
}
/// Rechnung mit Flächen; fast gleiche Punkte können sie abbrechen: dann mit um Zehntausendstel mm verschobenen Teilen
fn calc(op: Op, a: Multi, b: &[Multi]) -> Result<Multi, String> {
    if a.is_empty() || b.is_empty() {
        return Ok(a);
    }
    let mut last = Err(String::new());
    for k in 0..4 {
        let d = [k as f64 * 2.3e-4, k as f64 * 1.7e-4];
        let mut g = vec![a.clone()];
        g.extend(b.iter().map(|m| moved(m, d)));
        last = polyclip::run(op, &g);
        if last.is_ok() {
            break;
        }
    }
    last
}
pub fn union(a: Multi, b: &[Multi]) -> Result<Multi, String> {
    calc(Op::Union, a, b)
}
pub fn cut(a: Multi, b: &[Multi]) -> Result<Multi, String> {
    calc(Op::Difference, a, b)
}
pub fn moved(m: &Multi, d: XY) -> Multi {
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0] + d[0], q[1] + d[1]]).collect()).collect()).collect()
}
/// x0, y0, x1, y1
pub fn span(m: &Multi) -> [f64; 4] {
    m.iter().flatten().flatten().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])
}
/// Holz ohne die Löcher in mm²
#[cfg(test)]
pub fn wood(m: &Multi) -> f64 {
    m.iter().map(|p| p.iter().enumerate().map(|(i, r)| polygon_area(r).abs() * if i == 0 { 1.0 } else { -1.0 }).sum::<f64>()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_give_a_round_cutter_room_in_every_corner() {
        assert_eq!(slot(0.0, 0.0, 4.0, 20.0, 0.0, [true; 4]).len(), 4);
        // passt nicht hinein: bleibt ein Rechteck, das Fenster warnt
        assert_eq!(slot(0.0, 0.0, 4.0, 20.0, 5.0, [true; 4]).len(), 4);
        for (w, d) in [(12.0, 3.0), (4.0, 3.0), (3.0, 3.0)] {
            let s = slot(0.0, 0.0, w, 20.0, d, [true; 4]);
            let b = span(&area_of(s.clone()));
            // Kreis durch die Ecke: ragt r·(1 − 1/√2) über jede Seite hinaus
            let more = d / 2.0 * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
            assert!((b[0] + more).abs() < 0.02 && (b[3] - 20.0 - more).abs() < 0.02, "{w} {d}: {b:?}");
            for c in [[0.0, 0.0], [w, 0.0], [w, 20.0], [0.0, 20.0]] {
                assert!(s.iter().any(|q| (q[0] - c[0]).hypot(q[1] - c[1]) < 1e-6), "{w} {d} {c:?}");
            }
            assert!(polygon_area(&s) > w * 20.0, "gegen den Uhrzeiger und größer als das Rechteck");
            // keine Kreuzung: Vereinigung mit sich selbst ändert die Fläche nicht
            let u = union(area_of(s.clone()), &[area_of(s.clone())]).unwrap();
            assert!((wood(&u) - polygon_area(&s)).abs() < 1e-6 && u.len() == 1, "{w} {d}");
        }
        let one = slot(0.0, 0.0, 10.0, 10.0, 3.0, [true, false, false, false]);
        assert!(one.contains(&[10.0, 0.0]) && one.contains(&[10.0, 10.0]) && one.contains(&[0.0, 10.0]) && one.len() > 10);
    }

    #[test]
    fn corners_get_round_and_the_sides_stay() {
        // L-Form: außen 3, innen 5 gerundet; jede Ecke nimmt oder gibt r²·(1 − π/4)
        let l = [[0.0, 0.0], [40.0, 0.0], [40.0, 15.0], [15.0, 15.0], [15.0, 40.0], [0.0, 40.0]];
        let s = soften(&l, 3.0, 5.0);
        let q = 1.0 - PI / 4.0;
        let want = 40.0 * 15.0 + 15.0 * 25.0 - 5.0 * 9.0 * q + 25.0 * q;
        assert!((polygon_area(&s).abs() - want).abs() < 0.5, "{} {want}", polygon_area(&s));
        let b = span(&area_of(s));
        assert!(b.iter().zip([0.0, 0.0, 40.0, 40.0]).all(|(a, w)| (a - w).abs() < 0.02), "{b:?}");
        assert!((polygon_area(&round_rect(0.0, 0.0, 30.0, 10.0, 5.0)) - (200.0 + PI * 25.0)).abs() < 0.3);
        assert_eq!(round_rect(0.0, 0.0, 30.0, 10.0, 0.0).len(), 4);
    }
}
