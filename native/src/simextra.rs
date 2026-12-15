//! KLEINE RECHNUNGEN DER SIMULATIONS-SEITE (ohne Oberfläche), wie die App:
//! - Beispielprogramme (src/sim/examples.ts) – nur zum Ansehen, werden nie von selbst zum Job
//! - Anhalten beim Abspielen: Einzelsatz, M0/M1 (rules.rs der App: next_stop, halt_lines_of) und die Zeit mit dem
//!   Vorschub-Regler (scaled_time)
//! - Messen (src/sim/simMeasure.ts): Blickstrahl durch den Mauspunkt, Treffer auf dem Material, Abstand zweier Punkte
//!
//! Nur Anzeige: nichts davon schickt etwas an eine Maschine.
use crate::gcodesim::Program;
use crate::jsmath;
use crate::rules;

// ------------------------------------------------------------------ Beispiele (examples.ts)

/// Nummern der Beispiele (Texte sim.ex.<id>)
pub const EXAMPLES: [&str; 6] = ["contour", "arcs", "drilling", "boltCircle", "pocket", "dome"];

/// String(+v.toFixed(3))
fn f3(v: f64) -> String {
    jsmath::js_num(jsmath::to_fixed(v, 3).parse::<f64>().unwrap_or(f64::NAN))
}
fn n(v: f64) -> String {
    jsmath::js_num(v)
}

fn head(dia: f64) -> Vec<String> {
    vec![format!("(D={} mm)", n(dia)), "G21 G90 G17".into(), "M3 S12000".into(), "G4 P2".into(), "G0 Z5".into()]
}
fn tail() -> Vec<String> {
    vec!["G0 Z5".into(), "M5".into(), "M30".into()]
}
fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}
/// Kopf mit anderem Kommentar (head(d).map(l => l.startsWith("(") ? … : l))
fn head_as(dia: f64, comment: &str) -> Vec<String> {
    head(dia).into_iter().map(|l| if l.starts_with('(') { comment.to_string() } else { l }).collect()
}

/// Zeilen eines Beispiels; None = unbekannt
pub fn example(id: &str) -> Option<Vec<String>> {
    let mut out: Vec<String>;
    match id {
        "contour" => {
            out = head(3.0);
            out.push("G0 X8.5 Y8.5".into());
            for z in [-1.0, -2.0, -3.0] {
                out.push(format!("G1 Z{} F150", n(z)));
                out.extend(s(&["G1 X51.5 F600", "G1 Y31.5", "G1 X8.5", "G1 Y8.5"]));
            }
            out.extend(tail());
        }
        "arcs" => {
            out = head(3.0);
            out.extend(s(&["G0 X20 Y10", "G1 Z-1 F150", "G1 X40 F600", "G3 X50 Y20 I0 J10", "G1 Y20.5", "G3 X40 Y30.5 I-10 J0", "G1 X20", "G3 X10 Y20.5 R10", "G1 Y20", "G3 X20 Y10 R10"]));
            out.extend(tail());
        }
        "drilling" => {
            out = head_as(3.0, "(Drill D=3 mm)");
            out.extend(s(&["G98 G81 X10 Y10 Z-4 R1 F100", "X30", "X50", "G83 X10 Y30 Z-8 R1 Q2 F100", "X30", "X50", "G80"]));
            out.extend(tail());
        }
        "boltCircle" => {
            out = head(3.0);
            for k in 0..6 {
                let a = k as f64 * std::f64::consts::PI / 3.0;
                let x = 30.0 + 14.0 * jsmath::cos(a);
                let y = 20.0 + 14.0 * jsmath::sin(a);
                let (x1, ys) = (f3(x + 1.0), f3(y));
                out.push(format!("G0 X{x1} Y{ys}"));
                out.push("G1 Z0 F150".into());
                out.push(format!("G3 X{x1} Y{ys} I-1 J0 Z-1.5 F300"));
                out.push(format!("G3 X{x1} Y{ys} I-1 J0 Z-3"));
                out.push(format!("G3 X{x1} Y{ys} I-1 J0"));
                out.push(format!("G1 X{} Y{ys}", f3(x)));
                out.push("G0 Z5".into());
            }
            out.extend(s(&["M5", "M30"]));
        }
        "pocket" => {
            out = head(6.0);
            out.extend(s(&["G0 X30 Y20", "G1 Z0.5 F150"]));
            for next in [-1.5, -3.0] {
                out.push(format!("G1 Z{} F100", n(next)));
                for r in [2.0, 4.0, 6.0, 8.0, 10.0] {
                    out.push(format!("G1 X{} F500", n(30.0 + r)));
                    out.push(format!("G2 X{} Y20 I{} J0", n(30.0 + r), n(-r)));
                }
                out.push("G1 X30".into());
            }
            out.extend(tail());
        }
        "dome" => {
            out = head_as(6.0, "(Ball D=6 mm)");
            out.extend(s(&["G0 X10 Y10", "G1 Z0 F200"]));
            for k in 0..=10 {
                let y = 10.0 + k as f64 * 2.0;
                let fwd = k % 2 == 0;
                out.push(format!("G18 {} Z0 R45 F500", if fwd { "G2 X50" } else { "G3 X10" }));
                if k < 10 {
                    out.push(format!("G17 G1 Y{}", n(y + 2.0)));
                }
            }
            out.push("G17".into());
            out.extend(tail());
        }
        _ => return None,
    }
    Some(out)
}

// ------------------------------------------------------------------ Anhalten (simStops.ts → rules.rs)

/// Programm für rules.rs (wie das Fenster es übergibt)
pub fn rules_prog(p: &Program, lines_len: usize) -> rules::Prog {
    rules::Prog {
        n: p.x0.len(),
        line: p.line.iter().map(|&l| l as f64).collect(),
        t0: p.t0.clone(),
        dur: p.dur.iter().map(|&d| d as f64).collect(),
        kind: p.kind.iter().map(|&k| k as f64).collect(),
        total: p.total_time,
        lines_len,
    }
}

/// Wo und warum angehalten wird
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub time: f64,
    pub line: f64,
    /// "single", "break" oder "halt"
    pub why: &'static str,
}

/// erste Stelle nach `from` bis `to`, an der angehalten wird (nextStop)
pub fn next_stop(p: &rules::Prog, from: f64, to: f64, single: bool, breaks: &[f64], halts: &[f64]) -> Option<Stop> {
    let v = rules::next_stop(p, from, to, single, breaks, halts);
    let why = match v.get("why").and_then(|w| w.as_str())? {
        "single" => "single",
        "break" => "break",
        _ => "halt",
    };
    Some(Stop { time: v["time"].as_f64()?, line: v["line"].as_f64()?, why })
}

/// Zeilen mit M0/M1 (haltsOf): nur aufsteigend gültig, sonst keine
pub fn halts_of(text: &str) -> Vec<f64> {
    let h = rules::halt_lines_of(text.split('\n'));
    if h.windows(2).all(|w| w[1] > w[0]) {
        h.into_iter().map(|l| l as f64).collect()
    } else {
        vec![]
    }
}

/// Text neben dem Vorschub-Regler: „100 %“, sonst mit der Zeit dazu („150 % → 3:20“)
pub fn feed_label(pct: f64, p: Option<&rules::Prog>) -> String {
    let mut s = format!("{} %", jsmath::js_num(pct));
    if let Some(p) = p.filter(|_| pct != 100.0) {
        s += &format!(" → {}", crate::simtab::fmt_time(rules::scaled_time(p, pct / 100.0)));
    }
    s
}

// ------------------------------------------------------------------ Messen (simMeasure.ts)
// Winkel mit f64::cos/sin (System-libm wie Math.cos der App; libm::cos liegt z. B. bei 0,95 ein Bit daneben)

/// Punkt beim Messen; kind: "surface", "path", "end" oder "flat"
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MPoint {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub kind: &'static str,
}

/// Kamera wie camera() in simView.ts (Bildpunkte)
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub yaw: f64,
    pub pitch: f64,
    pub scale: f64,
    pub ox: f64,
    pub oy: f64,
    pub cx: f64,
    pub cy: f64,
    pub cz: f64,
}

/// Höhenraster für das Messen (Fräse)
pub struct HeightGrid<'a> {
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub cell: f64,
    pub t: f64,
    pub h: &'a [f32],
}

/// Punkt auf dem Strahl durch den Bildpunkt in der Höhe z; None = Blick genau waagerecht
pub fn ray_at(sx: f64, sy: f64, z: f64, c: &Camera) -> Option<(f64, f64)> {
    let (cp, sp) = (f64::cos(c.pitch), f64::sin(c.pitch));
    if cp < 0.02 {
        return None;
    }
    let u = (sx - c.ox) / c.scale;
    let v = -(sy - c.oy) / c.scale;
    let yr = (v - (z - c.cz) * sp) / cp;
    let (cw, sw) = (f64::cos(c.yaw), f64::sin(c.yaw));
    Some((c.cx + u * cw + yr * sw, c.cy - u * sw + yr * cw))
}

/// erste Stelle, an der der Strahl Material trifft; daneben oder durchgefräst = None
pub fn surface_hit(sx: f64, sy: f64, c: &Camera, g: &HeightGrid) -> Option<MPoint> {
    let at = |x: f64, y: f64| -> Option<f64> {
        let i = ((x - g.x0) / g.cell).floor();
        let j = ((y - g.y0) / g.cell).floor();
        (i >= 0.0 && j >= 0.0 && i < g.nx as f64 && j < g.ny as f64).then(|| g.h[j as usize * g.nx + i as usize] as f64)
    };
    let (sp, cp) = (f64::sin(c.pitch), f64::cos(c.pitch));
    if cp < 0.02 {
        return None;
    }
    let dz = if sp < 1e-3 { g.t } else { g.t.min((g.t / 4000.0).max((g.cell / 2.0) * cp / sp)) };
    let mut z = 0.0f64;
    loop {
        let zz = z.max(-g.t);
        let (px, py) = ray_at(sx, sy, zz, c)?;
        let h = at(px, py);
        if sp < 1e-3 {
            return match h {
                Some(h) if h > -g.t + 1e-6 => Some(MPoint { x: px, y: py, z: h.min(0.0), kind: "surface" }),
                _ => None,
            };
        }
        if let Some(h) = h.filter(|h| *h > -g.t + 1e-6 && *h >= zz - 1e-9) {
            let floor = h.min(0.0);
            return Some(MPoint { x: px, y: py, z: if floor - zz <= dz * 1.5 { floor } else { zz }, kind: "surface" });
        }
        if z <= -g.t {
            return None;
        }
        z -= dz;
    }
}

/// Abstand zweier Punkte (measured)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub dx: f64,
    pub dy: f64,
    pub dz: f64,
    pub xy: f64,
    pub d3: f64,
    pub angle: f64,
}

pub fn measured(a: &MPoint, b: &MPoint) -> Measured {
    let (dx, dy, dz) = (b.x - a.x, b.y - a.y, b.z - a.z);
    let xy = crate::gcodesim::hypot(&[dx, dy]);
    Measured { dx, dy, dz, xy, d3: crate::gcodesim::hypot(&[xy, dz]), angle: if xy > 1e-9 { jsmath::atan2(dy, dx) * 180.0 / std::f64::consts::PI } else { 0.0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn examples_same_as_the_app_line_for_line() {
        // native/tests/simex-fixtures.ts schreibt die Zeilen der App (src/sim/examples.ts)
        let v: Value = serde_json::from_str(include_str!("../tests/fixtures/simex-twins.json")).unwrap();
        let list = v["examples"].as_array().unwrap();
        assert_eq!(list.len(), EXAMPLES.len());
        for (e, id) in list.iter().zip(EXAMPLES) {
            assert_eq!(e["id"], id);
            let want: Vec<String> = e["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect();
            assert_eq!(example(id).unwrap(), want, "{id}");
        }
        assert!(example("nope").is_none());
    }

    #[test]
    fn measure_same_as_the_app() {
        let v: Value = serde_json::from_str(include_str!("../tests/fixtures/simex-twins.json")).unwrap();
        for c in v["measure"].as_array().unwrap() {
            let a = MPoint { x: c["a"][0].as_f64().unwrap(), y: c["a"][1].as_f64().unwrap(), z: c["a"][2].as_f64().unwrap(), kind: "path" };
            let b = MPoint { x: c["b"][0].as_f64().unwrap(), y: c["b"][1].as_f64().unwrap(), z: c["b"][2].as_f64().unwrap(), kind: "path" };
            let m = measured(&a, &b);
            let w = &c["m"];
            for (got, k) in [(m.dx, "dx"), (m.dy, "dy"), (m.dz, "dz"), (m.xy, "xy"), (m.d3, "d3"), (m.angle, "angle")] {
                assert_eq!(got, w[k].as_f64().unwrap(), "{k}");
            }
        }
        for c in v["ray"].as_array().unwrap() {
            let k = &c["cam"];
            let cam = Camera {
                yaw: k["yaw"].as_f64().unwrap(),
                pitch: k["pitch"].as_f64().unwrap(),
                scale: k["scale"].as_f64().unwrap(),
                ox: k["ox"].as_f64().unwrap(),
                oy: k["oy"].as_f64().unwrap(),
                cx: k["cx"].as_f64().unwrap(),
                cy: k["cy"].as_f64().unwrap(),
                cz: k["cz"].as_f64().unwrap(),
            };
            let p = ray_at(c["sx"].as_f64().unwrap(), c["sy"].as_f64().unwrap(), c["z"].as_f64().unwrap(), &cam);
            match &c["r"] {
                Value::Null => assert!(p.is_none()),
                r => {
                    let (x, y) = p.unwrap();
                    assert_eq!((x, y), (r["x"].as_f64().unwrap(), r["y"].as_f64().unwrap()));
                }
            }
        }
        // Treffer auf einem kleinen Raster mit einem Loch
        let g = &v["grid"];
        let h: Vec<f32> = g["h"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
        let grid = HeightGrid { nx: 8, ny: 8, x0: 0.0, y0: 0.0, cell: 1.0, t: 3.0, h: &h };
        for c in g["hits"].as_array().unwrap() {
            let k = &c["cam"];
            let cam = Camera {
                yaw: k["yaw"].as_f64().unwrap(),
                pitch: k["pitch"].as_f64().unwrap(),
                scale: k["scale"].as_f64().unwrap(),
                ox: k["ox"].as_f64().unwrap(),
                oy: k["oy"].as_f64().unwrap(),
                cx: k["cx"].as_f64().unwrap(),
                cy: k["cy"].as_f64().unwrap(),
                cz: k["cz"].as_f64().unwrap(),
            };
            let got = surface_hit(c["sx"].as_f64().unwrap(), c["sy"].as_f64().unwrap(), &cam, &grid);
            match &c["r"] {
                Value::Null => assert!(got.is_none(), "{c}"),
                r => {
                    let q = got.unwrap_or_else(|| panic!("{c}"));
                    assert_eq!((q.x, q.y, q.z), (r["x"].as_f64().unwrap(), r["y"].as_f64().unwrap(), r["z"].as_f64().unwrap()), "{c}");
                }
            }
        }
    }

    #[test]
    fn halts_and_single_block_stop_like_the_app() {
        let text = "G21\nG0 X0 Y0\nG1 X10 F600\nM0\nG1 X20\nM1\nG1 X30";
        let p = crate::gcodesim::parse(text, &crate::simtab::options());
        let rp = rules_prog(&p, text.split('\n').count());
        let halts = halts_of(text);
        assert_eq!(halts, vec![3.0, 5.0]);
        let st = next_stop(&rp, 0.0, p.total_time, false, &[], &halts).unwrap();
        assert_eq!((st.line, st.why), (3.0, "halt"));
        let st = next_stop(&rp, 0.0, p.total_time, true, &[], &[]).unwrap();
        assert_eq!(st.why, "single");
        assert!(next_stop(&rp, 0.0, p.total_time, false, &[], &[]).is_none());
        assert_eq!(feed_label(100.0, Some(&rp)), "100 %");
        assert!(feed_label(200.0, Some(&rp)).starts_with("200 % → "));
    }
}
