//! INNENVERZAHNUNG UND PLANETENGETRIEBE – Ergänzung zu geargen.rs (dort `build` für „ring“ und „planet“).
//!
//! Die Zahnlücke eines Hohlrads hat dieselbe Evolvente wie der Zahn eines Stirnrads mit gleicher Zähnezahl, nur um das
//! Spiel breiter; Kopf und Fuß sind vertauscht: Die Lücke reicht 1,25 m nach außen und 1 m nach innen, aber nie weiter
//! als bis zum Grundkreis (darunter gibt es keine Evolvente).
//!
//! Ob zwei Räder wirklich ineinander laufen, sagt keine Faustregel genau: `clash` dreht das kleine Rad in Schritten
//! durch einen Zahn und misst, wie weit eine Ecke im anderen Rad steckt.
use crate::geargen::{bore_area, bore_key, circle, clip, finish_wheel, gear_dims, gear_outline, one_part, part_json, rad, tooth_half_angle, Opts};
use crate::polyclip::{Multi, Op};
use crate::polyclip::Ring;
use crate::polyoffset::point_in_poly;
use serde_json::{json, Value};
use std::f64::consts::PI;

type XY = [f64; 2];

pub struct Hollow {
    /// Rand der Öffnung (geschlossen, erster Punkt am Ende noch einmal)
    pub pts: Ring,
    /// engste Stelle einer Zahnlücke: so dick darf der Fräser sein
    pub gap: f64,
    /// Kopfkreis (innen) und Fußkreis (außen), Radien
    pub tip: f64,
    pub root: f64,
    /// Zähne am Grundkreis gekürzt
    pub cut: bool,
}

pub(crate) fn turned(p: &[XY], a: f64, at: XY) -> Ring {
    let (s, c) = a.sin_cos();
    p.iter().map(|q| [at[0] + q[0] * c - q[1] * s, at[1] + q[0] * s + q[1] * c]).collect()
}

/// Öffnung eines Hohlrads mit `z` Zähnen; bei 0° liegt die Mitte einer Lücke
pub fn hollow(z: f64, m: f64, alpha: f64, backlash: f64) -> Hollow {
    let r = m * z / 2.0;
    let rb = r * rad(alpha).cos();
    let root = r + 1.25 * m;
    let want = r - m;
    let tip = want.max(rb + 0.02 * m);
    // das Spiel macht die Lücke breiter: halbes Spiel je Rad wie beim Stirnrad
    let half = |q: f64| tooth_half_angle(z, m, alpha, -backlash, 0.0, q).max(0.0);
    let n = 14;
    let flank: Vec<(f64, f64)> = (0..=n)
        .map(|i| {
            // gleiche Schritte auf der Evolvente, wie beim Stirnrad
            let u = |q: f64| ((q / rb).powi(2) - 1.0).max(0.0).sqrt();
            let v = u(tip) + (u(root) - u(tip)) * i as f64 / n as f64;
            let q = rb * (1.0 + v * v).sqrt();
            (q, half(q))
        })
        .collect();
    let pitch = 2.0 * PI / z;
    let mut pts: Ring = vec![];
    let arc = |q: f64, a0: f64, a1: f64, out: &mut Ring| {
        let n = (((a1 - a0).abs() * q / (m * 0.15).max(0.15)).ceil() as usize).max(1);
        out.extend((1..n).map(|i| a0 + (a1 - a0) * i as f64 / n as f64).map(|a| [q * a.cos(), q * a.sin()]));
    };
    for k in 0..z as usize {
        let c = k as f64 * pitch;
        pts.extend(flank.iter().map(|&(q, h)| [q * (c - h).cos(), q * (c - h).sin()]));
        let h = half(root);
        arc(root, c - h, c + h, &mut pts);
        pts.extend(flank.iter().rev().map(|&(q, h)| [q * (c + h).cos(), q * (c + h).sin()]));
        let h = half(tip);
        arc(tip, c + h, c + pitch - h, &mut pts);
    }
    pts.push(pts[0]);
    Hollow { pts, gap: 2.0 * root * half(root).sin(), tip, root, cut: want < tip - 1e-9 }
}

/// Abstand eines Punktes zum Rand
fn off(p: XY, ring: &[XY]) -> f64 {
    ring.windows(2)
        .map(|w| {
            let (d, e) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
            let l = d[0] * d[0] + d[1] * d[1];
            let t = if l > 0.0 { ((e[0] * d[0] + e[1] * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
            (e[0] - t * d[0]).hypot(e[1] - t * d[1])
        })
        .fold(f64::MAX, f64::min)
}

/// wie tief das kleine Rad beim Abrollen höchstens ins Hohlrad gerät (mm); 0 = läuft frei
pub fn clash(hole: &Hollow, z: f64, z1: f64, m: f64, alpha: f64, backlash: f64) -> Result<f64, String> {
    let wheel = gear_outline(z1, m, alpha, backlash, 0.0, 0.0)?.pts;
    let far = gear_dims(z1, m, alpha, 0.0).da / 2.0;
    let a = m * (z - z1) / 2.0;
    let steps = 10;
    let mut worst = 0.0_f64;
    for i in 0..steps {
        let turn = 2.0 * PI / z1 * i as f64 / steps as f64;
        let w = turned(&wheel, turn, [a, 0.0]);
        let h = turned(&hole.pts, turn * z1 / z, [0.0, 0.0]);
        // Ecken des Rads müssen in der Öffnung bleiben, Ecken der Öffnung dürfen nicht im Rad liegen
        for q in w.iter().filter(|q| q[0].hypot(q[1]) > hole.tip - 1e-6 && !point_in_poly(q[0], q[1], &h)) {
            worst = worst.max(off(*q, &h));
        }
        for q in h.iter().filter(|q| (q[0] - a).hypot(q[1]) < far && point_in_poly(q[0], q[1], &w)) {
            worst = worst.max(off(*q, &w));
        }
    }
    Ok(worst)
}

pub struct Planet {
    pub ring: f64,
    /// Mitte und Drehung jedes Planeten, Drehung des Hohlrads
    pub at: Vec<(XY, f64)>,
    pub ring_turn: f64,
    /// lassen sich alle gleichmäßig einsetzen?
    pub even: bool,
    /// freier Weg zwischen zwei Planeten (mm); unter 0 stoßen sie zusammen
    pub free: f64,
    /// Übersetzung Sonne → Träger bei festem Hohlrad
    pub ratio: f64,
}

/// Lage der Räder: Sonne ungedreht in der Mitte. An jeder Berührung steht einem Zahn eine Lücke gegenüber
pub fn planet(sun: f64, z: f64, n: usize, m: f64) -> Planet {
    let ring = sun + 2.0 * z;
    let a = m * (sun + z) / 2.0;
    let at: Vec<(XY, f64)> = (0..n)
        .map(|k| {
            let t = 2.0 * PI * k as f64 / n as f64;
            ([a * t.cos(), a * t.sin()], t + PI + (sun * t - PI) / z)
        })
        .collect();
    let free = if n > 1 { 2.0 * a * (PI / n as f64).sin() - m * (z + 2.0) } else { f64::MAX };
    Planet { ring, ring_turn: at.first().map_or(0.0, |p| z * p.1 / ring), at, even: (sun + ring) % n as f64 == 0.0, free, ratio: 1.0 + ring / sun }
}

/// Kranz um die Öffnung, mit Schraubenlöchern in der Mitte zwischen Zahnfuß und Rand. Ergebnis: Fläche, gesetzte Löcher passen?
fn rim(hole: Ring, root: f64, o: &Opts) -> Result<(Multi, f64, bool), String> {
    let out = root + o.rim;
    let mut geoms: Vec<Multi> = vec![vec![vec![circle(0.0, 0.0, out)?]], vec![vec![hole]]];
    let n = o.holes.round();
    let fits = o.ring_hole + 2.0 * MIN_WALL <= o.rim + 1e-9;
    if n >= 1.0 && fits {
        for i in 0..n as usize {
            let a = PI / 2.0 + 2.0 * PI * i as f64 / n;
            let r = root + o.rim / 2.0;
            geoms.push(vec![vec![circle(r * a.cos(), r * a.sin(), o.ring_hole / 2.0)?]]);
        }
    }
    Ok((clip(Op::Difference, &geoms)?, 2.0 * out, n < 1.0 || fits))
}
/// so viel Holz bleibt mindestens neben einem Schraubenloch (mm)
const MIN_WALL: f64 = 2.0;

/// „ring“ und „planet“ wie `geargen::build`
pub(crate) fn build(o: &Opts) -> Result<Value, String> {
    let (m, al, play) = (o.module, o.pressure_angle, o.backlash);
    let (bore, reach) = bore_area(o)?;
    let key = bore_key(o).map(|(b, t2)| json!({ "b": b, "t2": t2 }));
    let near = |df: f64| reach > 0.0 && reach > df / 2.0 - m;
    let (z, z2) = (o.teeth.round(), o.teeth2.round());
    let mut out = if o.kind == "ring" {
        let h = hollow(z, m, al, play);
        let (gap, tip, root, cut) = (h.gap, h.tip, h.root, h.cut);
        // größer als das Hohlrad geht nicht: dann nur das Hohlrad, das Fenster sagt es
        let wheel = o.pair && z2 < z - 2.0;
        let hit = if wheel { clash(&h, z, z2, m, al, play)? } else { 0.0 };
        let (ring, od, fits) = rim(h.pts, root, o)?;
        let mut v = json!({ "minGap": gap, "boreTooClose": false, "ring": { "z": z, "d": m * z, "tip": 2.0 * tip, "od": od, "cut": cut, "fits": fits, "tooBig": o.pair && !wheel } });
        let mut parts = vec![part_json(&ring, [0.0, 0.0])];
        if wheel {
            let a = m * (z - z2) / 2.0;
            let w = one_part(z2, 0.0, 0.0, &Opts { holes: 0.0, ..o.clone() }, &bore, reach)?;
            parts.push(part_json(&w.area, [a, 0.0]));
            v["minGap"] = json!(gap.min(w.root_gap));
            v["boreTooClose"] = json!(near(w.df));
            v["ring"]["pinion"] = json!({ "z": z2, "a": a, "clash": hit });
        }
        v["parts"] = json!(parts);
        v
    } else {
        let n = o.planets.round().clamp(2.0, 6.0) as usize;
        let p = planet(z, z2, n, m);
        let h = hollow(p.ring, m, al, play);
        let (gap, tip, root, cut) = (h.gap, h.tip, h.root, h.cut);
        let hit = clash(&h, p.ring, z2, m, al, play)?;
        let (ring, od, fits) = rim(turned(&h.pts, p.ring_turn, [0.0, 0.0]), root, o)?;
        let sun = one_part(z, 0.0, 0.0, &Opts { holes: 0.0, ..o.clone() }, &bore, reach)?;
        let mut parts = vec![part_json(&ring, [0.0, 0.0]), part_json(&sun.area, [0.0, 0.0])];
        // Planeten laufen frei auf runden Achsen, auch wenn die Sonne eine Nut hat
        let axle = if o.bore == "none" { 0.0 } else { o.bore_d / 2.0 };
        let axle_hole: Multi = if axle > 0.0 { vec![vec![circle(0.0, 0.0, axle)?]] } else { vec![] };
        let mut small = sun.root_gap;
        let mut planet_near = false;
        for (at, turn) in &p.at {
            let w = gear_outline(z2, m, al, play, 0.0, *turn)?;
            small = small.min(w.root_gap);
            planet_near = axle > 0.0 && axle > m * z2 / 2.0 - 2.25 * m;
            let (area, _) = finish_wheel(vec![vec![w.pts]], &axle_hole, axle, 0.0, 0.0, m)?;
            parts.push(part_json(&area, *at));
        }
        // Träger: Scheibe mit der Bohrung der Sonne und einem Loch je Achse, daneben gelegt
        let a = m * (z + z2) / 2.0;
        let plate = a + axle + (2.0 * m).max(5.0);
        let mut cuts: Vec<Multi> = vec![vec![vec![circle(0.0, 0.0, plate)?]]];
        if !bore.is_empty() {
            cuts.push(bore.clone());
        }
        if axle > 0.0 {
            for (at, _) in &p.at {
                cuts.push(vec![vec![circle(at[0], at[1], axle)?]]);
            }
        }
        parts.push(part_json(&if cuts.len() > 1 { clip(Op::Difference, &cuts)? } else { cuts.remove(0) }, [od / 2.0 + plate + 8.0, 0.0]));
        json!({ "parts": parts, "minGap": gap.min(small), "boreTooClose": near(sun.df) || planet_near,
            "ring": { "z": p.ring, "d": m * p.ring, "tip": 2.0 * tip, "od": od, "cut": cut, "fits": fits, "tooBig": false },
            "planet": { "sun": z, "z": z2, "n": n, "ratio": p.ratio, "axes": 2.0 * a, "even": p.even, "free": p.free, "clash": hit } })
    };
    out["holesMissing"] = json!(false);
    if let Some(k) = key.filter(|_| o.kind == "planet" || o.pair) {
        out["key"] = k;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(p: &[XY]) -> f64 {
        p.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>() / 2.0
    }

    #[test]
    fn a_hollow_wheel_has_teeth_of_the_right_width() {
        let h = hollow(40.0, 2.0, 20.0, 0.1);
        // Teilkreis 40 mm: Fuß 42,5, Kopf 38 (Grundkreis 37,59 liegt darunter)
        assert!((h.root - 42.5).abs() < 1e-9 && (h.tip - 38.0).abs() < 1e-9 && !h.cut);
        // Lücke auf dem Teilkreis: halbe Teilung π·m/2 und die Hälfte des Spiels
        let half = tooth_half_angle(40.0, 2.0, 20.0, -0.1, 0.0, 40.0);
        assert!((2.0 * half * 40.0 - (PI + 0.05)).abs() < 1e-9);
        assert!(area(&h.pts) > PI * 38.0 * 38.0 && area(&h.pts) < PI * 42.5 * 42.5);
        // die Lücke wird nach außen schmaler: 1,25 m außerhalb deutlich unter der halben Teilung
        assert!(h.gap > 1.0 && h.gap < 2.0, "{}", h.gap);
        // wenige Zähne: Kopf am Grundkreis gekürzt
        let h = hollow(24.0, 2.0, 20.0, 0.1);
        assert!(h.cut && h.tip > 24.0 * 20f64.to_radians().cos() && h.tip < 22.7);
    }

    #[test]
    fn wheels_roll_without_touching() {
        for (z, z1) in [(40.0, 16.0), (60.0, 20.0), (72.0, 30.0), (100.0, 17.0)] {
            let c = clash(&hollow(z, 2.0, 20.0, 0.1), z, z1, 2.0, 20.0, 0.1).unwrap();
            assert!(c < 0.02, "{z}/{z1}: {c}");
        }
        // fast gleich groß: die Zähne stoßen an
        let c = clash(&hollow(30.0, 2.0, 20.0, 0.1), 30.0, 27.0, 2.0, 20.0, 0.1).unwrap();
        assert!(c > 0.1, "{c}");
    }

    fn opts(v: Value) -> Opts {
        let mut o = json!({ "kind": "ring", "teeth": 60, "module": 2, "pressureAngle": 20, "backlash": 0.1, "shift": 0, "bore": "round", "boreD": 8, "keyAuto": true, "keyW": 3, "keyDepth": 1.4,
            "flat": 4.5, "holes": 4, "pair": true, "teeth2": 20, "rackBack": 6, "belt": "gt2", "flanges": false, "chain": "08B", "rim": 10, "ringHole": 4, "planets": 3 });
        for (k, x) in v.as_object().unwrap() {
            o[k] = x.clone();
        }
        serde_json::from_value(o).unwrap()
    }
    fn rings(p: &Value) -> usize {
        p["area"].as_array().unwrap().iter().map(|q| q.as_array().unwrap().len()).sum()
    }

    #[test]
    fn a_ring_with_its_pinion_becomes_two_parts() {
        let r = build(&opts(json!({}))).unwrap();
        let p = r["parts"].as_array().unwrap();
        // Hohlrad: Rand, Öffnung, vier Schraubenlöcher; Ritzel: Rand und Bohrung
        assert_eq!((p.len(), rings(&p[0]), rings(&p[1])), (2, 6, 2));
        // außen 2 × (60 + 2,5 + 10); Achsabstand 2 × (60 − 20) / 2
        assert_eq!((r["ring"]["od"].as_f64(), r["ring"]["pinion"]["a"].as_f64()), (Some(145.0), Some(40.0)));
        assert!(r["ring"]["pinion"]["clash"].as_f64().unwrap() < 0.02);
        // Kranz zu schmal für die Löcher: keine Löcher und ein Hinweis
        let r = build(&opts(json!({ "rim": 6 }))).unwrap();
        assert_eq!((rings(&r["parts"][0]), r["ring"]["fits"].as_bool()), (2, Some(false)));
        // Ritzel größer als das Hohlrad
        let r = build(&opts(json!({ "teeth2": 80 }))).unwrap();
        assert_eq!((r["parts"].as_array().unwrap().len(), r["ring"]["tooBig"].as_bool()), (1, Some(true)));
    }

    #[test]
    fn a_planet_gear_has_all_its_parts() {
        let r = build(&opts(json!({ "kind": "planet", "teeth": 18, "teeth2": 18, "bore": "dflat" }))).unwrap();
        let p = r["parts"].as_array().unwrap();
        // Hohlrad, Sonne, drei Planeten, Träger mit Mitte und drei Achsen
        assert_eq!((p.len(), rings(&p[1]), rings(&p[2]), rings(&p[5])), (6, 2, 2, 5));
        let q = &r["planet"];
        assert_eq!((q["ratio"].as_f64(), q["axes"].as_f64(), q["even"].as_bool()), (Some(4.0), Some(72.0), Some(true)));
        assert_eq!(r["ring"]["z"].as_f64(), Some(54.0));
        assert!(q["clash"].as_f64().unwrap() < 0.02 && q["free"].as_f64().unwrap() > 20.0);
    }

    #[test]
    fn planets_sit_in_both_wheels() {
        let (m, sun, z, n) = (2.0, 18.0, 15.0, 3);
        let p = planet(sun, z, n, m);
        // Hohlrad 48; (18 + 48) / 3 = 22; Übersetzung 1 + 48/18
        assert_eq!((p.ring, p.even), (48.0, true));
        assert!((p.ratio - 3.6666667).abs() < 1e-6);
        // Achsabstand 33, Sehne 57,16, Kopfkreis 34
        assert!((p.free - (66.0 * (PI / 3.0).sin() - 34.0)).abs() < 1e-9);
        let s = gear_outline(sun, m, 20.0, 0.1, 0.0, 0.0).unwrap().pts;
        let hole = turned(&hollow(48.0, m, 20.0, 0.1).pts, p.ring_turn, [0.0, 0.0]);
        for (at, turn) in &p.at {
            let w = turned(&gear_outline(z, m, 20.0, 0.1, 0.0, 0.0).unwrap().pts, *turn, *at);
            assert!(w.iter().filter(|q| point_in_poly(q[0], q[1], &s)).all(|q| off(*q, &s) < 0.02));
            assert!(s.iter().filter(|q| point_in_poly(q[0], q[1], &w)).all(|q| off(*q, &w) < 0.02));
            assert!(w.iter().filter(|q| !point_in_poly(q[0], q[1], &hole)).all(|q| off(*q, &hole) < 0.02));
            assert!(hole.iter().filter(|q| point_in_poly(q[0], q[1], &w)).all(|q| off(*q, &w) < 0.02));
        }
        // 17 + 47 = 64 geht nicht durch 3; vier große Planeten passen nicht nebeneinander
        assert!(!planet(17.0, 15.0, 3, 2.0).even);
        assert!(planet(12.0, 30.0, 4, 2.0).free < 0.0);
    }
}
