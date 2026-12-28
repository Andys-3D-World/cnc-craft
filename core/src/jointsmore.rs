//! WEITERE HOLZVERBINDUNGEN (zu joints.rs): Zapfen in Schlitzen, Bretter über Kreuz gesteckt, Puzzle-Verbindung und
//! Schwalbenschwanz-Schlüssel. Teil A liegt links von x = 0, Teil B rechts davon; Schlüssel kommen als dritte Fläche dazu.
//! Spiel wie bei joints.rs: jede Fläche rückt um die Hälfte zurück.
use crate::flatkit::{area_of, circle, rect};
use crate::jsmath::js_round;
use crate::joints::{add_bones, offset_area, JointOptions};
use crate::polyclip::{self, Multi, Op};
use std::f64::consts::PI;

pub const KINDS: [&str; 4] = ["tenon", "cross", "puzzle", "key"];

#[derive(Default, Clone, Debug)]
pub struct Made {
    pub a: Multi,
    pub b: Multi,
    /// ein Schlüssel (nur bei `key`), so oft wie `n`
    pub key: Multi,
    pub n: usize,
    pub bones: usize,
    pub warnings: Vec<&'static str>,
}

fn join(op: Op, a: Multi, b: Vec<Multi>) -> Result<Multi, String> {
    let mut g = vec![a];
    g.extend(b);
    polyclip::run(op, &g)
}
/// alle Ecken so rund, dass ein Fräser mit Radius r sie außen und innen fahren kann
fn eased(m: Multi, r: f64) -> Result<Multi, String> {
    if r <= 0.0 {
        return Ok(m);
    }
    let m = offset_area(&offset_area(&m, -r)?, r)?;
    offset_area(&offset_area(&m, r)?, -r)
}

pub fn joint(o: &JointOptions) -> Result<Made, String> {
    let (w, t) = (o.width.max(10.0), o.thickness.max(0.5));
    let n = js_round(o.count).max(1.0);
    let half = o.clearance / 2.0;
    let r = o.tool / 2.0;
    let mut out = Made { n: n as usize, ..Default::default() };
    match o.kind.as_str() {
        "tenon" => {
            // n Zapfen, dazwischen und am Rand gleich viel Holz: Teil A steht senkrecht mitten auf Teil B
            let s = w / (2.0 * n + 1.0);
            let la = o.length_a.max(2.0 * t);
            let lb = o.length_b.max(3.0 * t);
            let at = |i: usize| s * (2 * i + 1) as f64;
            let tenons = (0..out.n).map(|i| rect(-0.01, at(i), t, at(i) + s)).collect();
            let holes = (0..out.n).map(|i| rect(lb / 2.0 - t / 2.0, at(i), lb / 2.0 + t / 2.0, at(i) + s)).collect();
            let a = join(Op::Union, rect(-la, 0.0, 0.0, w), tenons)?;
            let b = join(Op::Difference, rect(0.0, 0.0, lb, w), holes)?;
            let (a, na) = add_bones(a, r + 0.02, &o.relief)?;
            let (b, nb) = add_bones(b, r + 0.02, &o.relief)?;
            (out.a, out.b, out.bones) = (offset_area(&a, -half)?, offset_area(&b, -half)?, na + nb);
            if o.tool > 0.0 && (s - o.clearance).min(t) < o.tool {
                out.warnings.push("joint.warnSlim");
            }
            if o.tool > 0.0 && o.relief == "none" {
                out.warnings.push("joint.warnNoBone");
            }
        }
        "cross" => {
            // hochkant: A hat die Schlitze oben, B unten, beide bis zur Hälfte
            let board = |x0: f64, l: f64, top: bool| -> Result<(Multi, usize), String> {
                let slots = (1..=out.n).map(|k| {
                    let x = x0 + l * k as f64 / (n + 1.0);
                    if top { rect(x - t / 2.0, w / 2.0, x + t / 2.0, w + 1.0) } else { rect(x - t / 2.0, -1.0, x + t / 2.0, w / 2.0) }
                });
                add_bones(join(Op::Difference, rect(x0, 0.0, x0 + l, w), slots.collect())?, r + 0.02, &o.relief)
            };
            let least = (n + 1.0) * 2.0 * t;
            let (la, lb) = (o.length_a.max(least), o.length_b.max(least));
            let ((a, na), (b, nb)) = (board(-la, la, true)?, board(0.0, lb, false)?);
            (out.a, out.b, out.bones) = (offset_area(&a, -half)?, offset_area(&b, -half)?, na + nb);
            if o.tool > 0.0 && t < o.tool {
                out.warnings.push("joint.warnSlim");
            }
            if o.tool > 0.0 && o.relief == "none" {
                out.warnings.push("joint.warnNoBone");
            }
        }
        "puzzle" => {
            // runde Köpfe auf einem Hals: hält ohne Leim in der Fläche
            let p = w / n;
            let d = o.depth.max(3.0);
            let head = (d * 0.36).min(p * 0.31);
            let neck = head * 1.25;
            let x = d - head;
            let shapes = |grow: f64| -> Vec<Multi> {
                (0..out.n).flat_map(|i| {
                    let c = (i as f64 + 0.5) * p;
                    [rect(-0.01, c - neck / 2.0 - grow, x, c + neck / 2.0 + grow), area_of(circle([x, c], head + grow))]
                }).collect()
            };
            let ease = (r + half).max(head * 0.12);
            let (la, lb) = (o.length_a.max(2.0), o.length_b.max(d + 4.0));
            let a = join(Op::Union, rect(-la, 0.0, 0.0, w), shapes(0.0))?;
            let mut b = join(Op::Difference, rect(0.0, 0.0, lb, w), shapes(0.0))?;
            let a = keep_box(eased(grow_box(a, 40.0, 0)?, ease)?, [-la, 0.0, d + 1.0, w])?;
            b = keep_box(eased(grow_box(b, 40.0, 1)?, ease)?, [0.0, 0.0, lb, w])?;
            (out.a, out.b) = (offset_area(&a, -half)?, offset_area(&b, -half)?);
            if neck < o.tool + 1.0 || p - 2.0 * head < o.tool + 1.0 || neck < 2.0 {
                out.warnings.push("joint.warnKnob");
            }
        }
        _ => {
            // Schlüssel wie eine Fliege: schmal an der Fuge, breit im Holz
            let p = w / n;
            let d = o.depth.max(3.0);
            let wide = (p * 0.6).min(2.4 * d);
            let slim = wide - 2.0 * d * (o.angle.clamp(3.0, 30.0) * PI / 180.0).tan();
            let ease = if o.tool > 0.0 { r + half.max(0.05) } else { 0.0 };
            let bow = |c: [f64; 2]| {
                let (a, b) = (wide / 2.0, slim.max(0.6) / 2.0);
                area_of(vec![[c[0] - d, c[1] - a], [c[0], c[1] - b], [c[0] + d, c[1] - a], [c[0] + d, c[1] + a], [c[0], c[1] + b], [c[0] - d, c[1] + a]])
            };
            // rund nur an den vier äußeren Ecken; die Taille liegt genau in der Fuge
            let soft = |m: Multi| -> Result<Multi, String> { if ease > 0.0 { offset_area(&offset_area(&m, -ease)?, ease) } else { Ok(m) } };
            let holes: Vec<Multi> = (0..out.n).map(|i| soft(bow([0.0, (i as f64 + 0.5) * p]))).collect::<Result<_, _>>()?;
            let (la, lb) = (o.length_a.max(d + 4.0), o.length_b.max(d + 4.0));
            let a = join(Op::Difference, rect(-la, 0.0, 0.0, w), holes.clone())?;
            let b = join(Op::Difference, rect(0.0, 0.0, lb, w), holes)?;
            (out.a, out.b) = (offset_area(&a, -half)?, offset_area(&b, -half)?);
            out.key = offset_area(&soft(bow([d, wide / 2.0]))?, -half)?;
            if slim < (o.tool + 1.0).max(2.0) || out.key.len() != 1 {
                out.warnings.push("joint.warnKey");
            }
        }
    }
    if out.a.len() > 1 || out.b.len() > 1 {
        out.warnings.push("joint.warnNarrow");
    }
    Ok(out)
}

/// Platte vor dem Runden nach außen verlängern, damit ihre eigenen Ecken scharf bleiben (`side` 0: A links, 1: B rechts)
fn grow_box(m: Multi, d: f64, side: usize) -> Result<Multi, String> {
    let b = crate::flatkit::span(&m);
    let (lo, hi) = (b[1], b[3]);
    let (x0, x1) = if side == 0 { (b[0] - d, 0.0) } else { (0.0, b[2] + d) };
    let far = if side == 0 { rect(b[0] - d, lo - d, b[0] + 1.0, hi + d) } else { rect(b[2] - 1.0, lo - d, b[2] + d, hi + d) };
    join(Op::Union, m, vec![far, rect(x0, lo - d, x1, lo), rect(x0, hi, x1, hi + d)])
}
fn keep_box(m: Multi, b: [f64; 4]) -> Result<Multi, String> {
    join(Op::Intersection, m, vec![rect(b[0], b[1], b[2], b[3])])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flatkit::{common, material, span, thinnest};

    fn opts(kind: &str) -> JointOptions {
        JointOptions { kind: kind.into(), width: 120.0, thickness: 12.0, count: 3.0, length_a: 80.0, length_b: 100.0, tool: 0.0, clearance: 0.2, relief: "dogbone".into(), angle: 10.0, depth: 15.0 }
    }
    /// numbers by hand: 120 mm, 3 tenons → 7 fields of 17.14 mm
    #[test]
    fn tenons_fit_their_mortises() {
        let j = joint(&opts("tenon")).unwrap();
        let s = 120.0 / 7.0;
        let a = span(&j.a);
        assert!((a[2] - 11.9).abs() < 0.03 && (a[0] + 79.9).abs() < 0.03, "{a:?}");
        assert_eq!((j.b.len(), j.b[0].len()), (1, 4));
        // Loch: Zapfenbreite + Spiel, Dicke + Spiel; Zapfen: Breite − Spiel
        let h = span(&vec![vec![j.b[0][1].clone()]]);
        assert!((h[2] - h[0] - 12.2).abs() < 0.03 && (h[3] - h[1] - s - 0.2).abs() < 0.03, "{h:?}");
        let tip = common(j.a.clone(), rect(6.0, 0.0, 20.0, 120.0)).unwrap();
        assert_eq!(tip.len(), 3);
        let q = span(&vec![tip[0].clone()]);
        assert!((q[3] - q[1] - s + 0.2).abs() < 0.03, "{q:?}");
        // gefräst: vier Dogbones je Loch, zwei je Zapfenfuß
        assert_eq!(joint(&JointOptions { tool: 3.0, ..opts("tenon") }).unwrap().bones, 3 * 4 + 6);
    }
    #[test]
    fn crossed_boards_reach_the_middle() {
        let j = joint(&opts("cross")).unwrap();
        assert_eq!((j.a.len(), j.b.len(), j.bones), (1, 1, 12));
        // drei Schlitze, 12,2 breit, 60,1 tief
        let cut = |m: &Multi, l: f64| (l - 0.2) * 119.8 - material(m);
        assert!((cut(&joint(&JointOptions { relief: "none".into(), ..opts("cross") }).unwrap().a, 96.0) - 3.0 * 12.2 * 60.0).abs() < 1.0);
    }
    #[test]
    fn flat_joints_do_not_overlap_and_hold() {
        for kind in ["puzzle", "key"] {
            for (count, depth, tool) in [(3.0, 15.0, 0.0), (1.0, 20.0, 3.0), (5.0, 10.0, 1.0), (4.0, 15.0, 3.175)] {
                let o = JointOptions { count, depth, tool, ..opts(kind) };
                let j = joint(&o).unwrap();
                let name = format!("{kind} {count} {tool}");
                assert!(j.warnings.is_empty(), "{name} {:?}", j.warnings);
                assert_eq!((j.a.len(), j.b.len()), (1, 1), "{name}");
                assert!(material(&common(j.a.clone(), j.b.clone()).unwrap()) < 0.01, "{name}");
                // ringsum genau das Spiel: was fehlt, ist die Fuge
                let keys = if kind == "key" { material(&j.key) * count } else { 0.0 };
                let gap = 180.0 * 120.0 - material(&j.a) - material(&j.b) - keys;
                assert!(gap > 0.0 && gap < 0.2 * 4.5 * (120.0 + count * 4.0 * depth) + 30.0, "{name} {gap}");
                assert!(thinnest(&j.a).map_or(9.0, |x| x.0) > 1.9 && thinnest(&j.b).map_or(9.0, |x| x.0) > 1.9, "{name}");
                // hält: um 1 mm auseinandergezogen stoßen die Teile an
                let away = crate::flatkit::moved(&j.b, [1.5, 0.0]);
                if kind == "puzzle" {
                    assert!(material(&common(j.a.clone(), away).unwrap()) > 0.5, "{name}");
                } else {
                    let put = crate::flatkit::moved(&j.key, [-depth, 0.5 * 120.0 / count - (0.6 * 120.0 / count).min(2.4 * depth) / 2.0]);
                    assert!(material(&common(put.clone(), j.b.clone()).unwrap()) < 0.01 && material(&common(put, away).unwrap()) > 0.3, "{name}");
                }
            }
        }
    }
    #[test]
    fn too_many_for_the_width() {
        assert_eq!(joint(&JointOptions { count: 40.0, ..opts("puzzle") }).unwrap().warnings, ["joint.warnKnob"]);
        assert!(joint(&JointOptions { count: 40.0, ..opts("key") }).unwrap().warnings.contains(&"joint.warnKey"));
    }
}
