//! G-CODE FÜR 3D-FRÄSEN (Relief, Schale, Freiform, Drehachse) – wie gcode3d / rampIn / stats3d in src/cam3d.ts bisher,
//! Zeichen für Zeichen (tests/gcode3dRust.test.ts vergleicht mit der TypeScript-Fassung). Die Bahnen selbst rechnet
//! cam3d.rs bzw. rotary3d.rs; hier wird nur der Text geschrieben: G21/G90, sichere Höhe, je Werkzeug Drehzahl und
//! Vorschub, zwischen Schruppen und Schlichten Werkzeugwechsel, je Bahn hoch – hinfahren – knapp über das Material –
//! eintauchen (oder Rampe) – Vorschub; nur geänderte Achsen werden geschrieben.
//! Texte kommen übersetzt und schon in ASCII aus dem Fenster (ascii(tMm(key))), Namen ebenso.

use crate::gcodesim::{hypot2, hypot3, mn, mx};
use crate::jsmath::{js_num, js_round, tan, to_fixed};
use std::collections::HashMap;
use std::f64::consts::PI;

const SAFE_Z: f64 = 5.0; // wie cam.ts
const CLEAR: f64 = 1.0; // so weit über dem Material im Eilgang anfahren, dann eintauchen

/// Bahn im Vorschub: kind 0 = Schruppen, 1 = Schlichten, 2 = Gravieren, 3 = Ausschneiden; top = höchstens bis hier steht noch Material;
/// a = Drehachse von mehreren Seiten (NaN = keine Drehung)
pub struct Path {
    pub kind: u32,
    pub layer: u32,
    pub top: f64,
    pub a: f64,
    pub pts: Vec<f32>,
}

/// Werkzeug, wie es im Fenster steht (fehlende Zahlen = NaN); change = Anfang der Wechsel-Zeile („M0 “ / „M6 T3 “)
pub struct Tool {
    pub name: String,
    pub diameter: f64,
    pub feedrate: f64,
    pub plunge_feed: f64,
    pub rpm: f64,
    pub ramp_angle: f64,
    pub change: String,
}

pub struct Op {
    pub tool: Tool,
    pub allowance: f64,
    pub step_down: f64,
}

pub struct Job {
    pub name: String,
    pub rough: Option<Op>,
    pub finish: Option<Op>,
    /// Gravieren auf der Modellfläche (Art 2); allowance = Tiefe ab der Fläche
    pub engrave: Option<Op>,
    /// das Teil ausschneiden (Art 3, zuletzt); allowance = Tiefe
    pub cutout: Option<Op>,
    pub texts: HashMap<String, String>,
    /// „M3“ oder „M4“ (Drehrichtung aus den Einstellungen)
    pub spindle: String,
    /// Datei für eine Steuerung mit Werkzeugtabelle: auch das erste Werkzeug mit Nummer
    pub tool_table: bool,
    pub default_plunge: f64,
    /// "" = flach, "wrap" = rundum, "index" = mehrere Seiten
    pub rotary: String,
}

/// `v || d` in JavaScript
fn or(v: f64, d: f64) -> f64 {
    if v == 0.0 || v.is_nan() {
        d
    } else {
        v
    }
}

struct W<'a> {
    job: &'a Job,
    g: String,
    lx: String,
    ly: String,
    lz: String,
}

impl W<'_> {
    /// Kommentar in Klammern aus einem Textbaustein; Platzhalter der Reihe nach ersetzt wie tMm
    fn c(&self, key: &str, p: &[(&str, String)]) -> String {
        let mut s = self.job.texts.get(key).cloned().unwrap_or_else(|| key.to_string());
        for (k, v) in p {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        format!("({s})")
    }
    /// nur geänderte Achsen schreiben (kürzerer G-Code)
    fn mv(&mut self, cmd: &str, x: Option<f64>, y: Option<f64>, z: Option<f64>, extra: &str) {
        let mut s = cmd.to_string();
        for (v, last, ax) in [(x, &mut self.lx, 'X'), (y, &mut self.ly, 'Y'), (z, &mut self.lz, 'Z')] {
            if let Some(v) = v {
                let f = to_fixed(v, 3);
                if f != *last {
                    s.push(' ');
                    s.push(ax);
                    s.push_str(&f);
                    *last = f;
                }
            }
        }
        if s.len() != cmd.len() || !extra.is_empty() {
            self.g.push_str(&s);
            self.g.push_str(extra);
            self.g.push('\n');
        }
    }
}

/// G-Code für Schruppen + Schlichten
pub fn gcode(paths: &[Path], job: &Job) -> String {
    let f2 = |v: f64| to_fixed(v, 2);
    let ops: Vec<(&Op, u32)> = [(&job.rough, 0u32), (&job.finish, 1u32), (&job.engrave, 2u32), (&job.cutout, 3u32)]
        .into_iter()
        .filter_map(|(o, k)| o.as_ref().filter(|_| paths.iter().any(|p| p.kind == k)).map(|o| (o, k)))
        .collect();
    let mut w = W {
        job,
        g: String::new(),
        lx: "NaN".into(),
        ly: "NaN".into(),
        lz: "NaN".into(),
    };
    let mut g = format!("{}\n", w.c("c3d.gcHead", &[("name", job.name.clone())]));
    g += &format!("G21 {}\n", w.c("gc.unitMm", &[]));
    g += &format!("G90 {}\n", w.c("gc.absolute", &[]));
    g += &format!("G0 Z{} {}\n", f2(SAFE_Z), w.c("gc.safeZ", &[]));
    if ops.len() > 1 {
        g += &format!("{}\n", w.c("gc.toolList", &[("n", ops.len().to_string())]));
        for (i, (o, _)) in ops.iter().enumerate() {
            let item = w.c(
                "gc.toolListItem",
                &[
                    ("i", (i + 1).to_string()),
                    ("name", o.tool.name.clone()),
                    ("d", to_fixed(o.tool.diameter, 1)),
                ],
            );
            g += &format!("{item}\n");
        }
    }
    w.g = g;
    let mut la = 0.0f64;
    for (gi, (o, kind)) in ops.iter().enumerate() {
        let tl = &o.tool;
        let feed = mx(10.0, js_round(or(tl.feedrate, 600.0)));
        let plunge = mx(10.0, js_round(or(tl.plunge_feed, job.default_plunge)));
        let rpm = js_round(or(tl.rpm, 10000.0));
        let d1 = to_fixed(tl.diameter, 1);
        let item = |w: &W, key: &str| w.c(key, &[("i", (gi + 1).to_string()), ("name", tl.name.clone()), ("d", d1.clone())]);
        if gi > 0 {
            let s = format!(
                "\nG0 Z{}\nM5 {}\n{}{}\n",
                f2(SAFE_Z),
                w.c("gc.spindleOff", &[]),
                tl.change,
                item(&w, if job.tool_table { "gc.toolLoad" } else { "gc.toolChange" })
            );
            w.g += &s;
            w.lz = to_fixed(SAFE_Z, 3);
        } else if job.tool_table {
            let s = format!("{}{}\n", tl.change, item(&w, "gc.toolLoad"));
            w.g += &s;
        }
        let s = format!("\n{}\n", w.c("gc.tool", &[("name", tl.name.clone()), ("d", d1.clone())]));
        w.g += &s;
        let s = format!(
            "{} S{} {}\n",
            job.spindle,
            js_num(rpm),
            w.c("gc.spindleOn", &[("rpm", js_num(rpm))])
        );
        w.g += &s;
        if gi > 0 {
            let s = format!("G4 P2 {}\n", w.c("gc.spinUp", &[]));
            w.g += &s;
        }
        let s = format!("F{} {}\n", js_num(feed), w.c("gc.feed", &[("f", js_num(feed))]));
        w.g += &s;
        let s = match *kind {
            0 => w.c("c3d.gcRough", &[("a", js_num(o.allowance)), ("z", js_num(o.step_down))]),
            1 => w.c("c3d.gcFinish", &[]),
            2 => w.c("c3d.gcEngrave", &[("d", js_num(o.allowance))]),
            _ => w.c("nat.cut3.gc", &[("d", js_num(o.allowance))]),
        };
        w.g += &s;
        w.g.push('\n');
        w.lz = to_fixed(SAFE_Z, 3);
        let mut layer: i64 = -1;
        let (fs, ps) = (format!(" F{}", js_num(feed)), format!(" F{}", js_num(plunge)));
        for p in paths {
            if p.kind != *kind || p.pts.len() < 3 {
                continue;
            }
            let at = |i: usize| p.pts[i] as f64;
            let n = p.pts.len() / 3;
            if *kind == 0 && p.layer as i64 != layer {
                layer = p.layer as i64;
                let s = format!("{}\n", w.c("c3d.gcLayer", &[("z", f2(at(2)))]));
                w.g += &s;
            }
            // hoch, hinfahren, bis knapp über das Material, eintauchen
            w.mv("G0", None, None, Some(SAFE_Z), "");
            // mehrere Seiten: oben die Drehachse auf die nächste Seite drehen
            if (p.a - la).abs() > 1e-6 {
                la = p.a;
                let a4 = js_num(to_fixed(p.a, 4).parse::<f64>().unwrap_or(f64::NAN));
                let a1 = js_num(to_fixed(p.a, 1).parse::<f64>().unwrap_or(f64::NAN));
                let s = format!("G0 A{a4} {}\n", w.c("r3d.gcSide", &[("a", a1)]));
                w.g += &s;
            }
            w.mv("G0", Some(at(0)), Some(at(1)), None, "");
            let approach = mn(SAFE_Z, p.top + CLEAR);
            if approach < SAFE_Z - 1e-6 {
                w.mv("G0", None, None, Some(approach), "");
            }
            // rundum: Bahnen folgen der Oberfläche – die Rampe (gerade schräg nach unten) könnte ins Modell fahren
            let ramp_angle = if tl.ramp_angle.is_nan() { 0.0 } else { tl.ramp_angle };
            let ramp = *kind == 0 && job.rotary.is_empty() && ramp_angle > 0.0 && approach - at(2) > 0.2;
            if ramp {
                ramp_in(&mut w, &p.pts, approach, mn(45.0, ramp_angle), mx(1.0, tl.diameter), &ps);
            } else {
                w.mv("G1", None, None, Some(at(2)), &ps);
            }
            for i in 1..n {
                w.mv(
                    "G1",
                    Some(at(i * 3)),
                    Some(at(i * 3 + 1)),
                    Some(at(i * 3 + 2)),
                    if i == 1 { &fs } else { "" },
                );
            }
        }
        w.mv("G0", None, None, Some(SAFE_Z), "");
    }
    // rundum: A nicht zurückdrehen (stünde nach vielen Umdrehungen sonst lange); mehrere Seiten: A wieder auf 0
    let park = match job.rotary.as_str() {
        "wrap" => "G0 X0",
        "index" => "G0 X0 Y0 A0",
        _ => "G0 X0 Y0",
    };
    let s = format!(
        "\nG0 Z{}\nM5 {}\n{park} {}\nM30 {}\n",
        f2(SAFE_Z),
        w.c("gc.spindleOff", &[]),
        w.c("gc.park", &[]),
        w.c("gc.end", &[])
    );
    w.g += &s;
    w.g
}

/// Rampe: auf dem ersten Stück der Bahn (bis 3 × Ø) hin und her, dabei schräg nach unten – endet genau am Startpunkt
/// auf Tiefe. Das Stück liegt in der Fläche, die in dieser Schicht ohnehin ausgeräumt wird.
fn ramp_in(w: &mut W, p: &[f32], z_top: f64, angle: f64, dia: f64, plunge: &str) {
    let at = |i: usize| p[i] as f64;
    let (z0, n) = (at(2), p.len() / 3);
    let mut stretch: Vec<[f64; 2]> = vec![[at(0), at(1)]];
    let mut l = 0.0;
    let mut i = 1;
    while i < n && l < 3.0 * dia {
        let last = stretch[stretch.len() - 1];
        let d = hypot2(at(i * 3) - last[0], at(i * 3 + 1) - last[1]);
        if d >= 1e-6 {
            l += d;
            stretch.push([at(i * 3), at(i * 3 + 1)]);
        }
        i += 1;
    }
    if l < 0.5 {
        w.mv("G1", None, None, Some(z0), plunge);
        return;
    }
    let drop = z_top - z0;
    let trips = mx(1.0, (drop / tan(angle * PI / 180.0) / (2.0 * l)).ceil());
    let slope = drop / (2.0 * l * trips);
    let mut travelled = 0.0;
    let mut first = true;
    let back: Vec<[f64; 2]> = stretch.iter().rev().copied().collect();
    let mut k = 0.0;
    while k < trips {
        for seq in [&stretch, &back] {
            for i in 1..seq.len() {
                travelled += hypot2(seq[i][0] - seq[i - 1][0], seq[i][1] - seq[i - 1][1]);
                w.mv(
                    "G1",
                    Some(seq[i][0]),
                    Some(seq[i][1]),
                    Some(mx(z0, z_top - slope * travelled)),
                    if first { plunge } else { "" },
                );
                first = false;
            }
        }
        k += 1.0;
    }
    w.mv("G1", None, None, Some(z0), "");
}

pub fn path_len(p: &Path) -> f64 {
    let at = |i: usize| p.pts[i] as f64;
    let mut l = 0.0;
    let mut i = 3;
    while i < p.pts.len() {
        l += hypot3(at(i) - at(i - 3), at(i + 1) - at(i - 2), at(i + 2) - at(i - 1));
        i += 3;
    }
    l
}

/// Länge (m) je Art und grobe Laufzeit (min); feed_* = Vorschub der Werkzeuge (NaN = fehlt). Gravieren zählt bei der
/// Länge zum Schlichten, Ausschneiden nur bei der Zeit
pub fn stats(paths: &[Path], feed_rough: f64, feed_finish: f64, feed_engrave: f64, feed_cut: f64) -> [f64; 3] {
    let (mut r, mut f, mut e, mut c) = (0.0, 0.0, 0.0, 0.0);
    for p in paths {
        match p.kind {
            0 => r += path_len(p),
            1 => f += path_len(p),
            2 => e += path_len(p),
            _ => c += path_len(p),
        }
    }
    let feed = |v: f64| mx(10.0, or(v, 600.0));
    // + etwa 3 s je Bahn für Hochfahren, Anfahren, Eintauchen
    let minutes = r / feed(feed_rough) + f / feed(feed_finish) + e / feed(feed_engrave) + if c > 0.0 { c / feed(feed_cut) } else { 0.0 } + paths.len() as f64 * 0.05;
    [r / 1000.0, (f + e) / 1000.0, minutes]
}

/// Bahnen aus dem Binärteil: je Bahn u32 kind, u32 layer, f64 top, f64 a, u32 n, n × f32
pub fn read_paths(mut b: &[u8]) -> Result<Vec<Path>, String> {
    let mut out = vec![];
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
        if b.len() < n {
            return Err("gcode3d: paths".into());
        }
        let (h, t) = b.split_at(n);
        *b = t;
        Ok(h)
    }
    let u32_ = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
    let f64_ = |s: &[u8]| f64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]);
    while !b.is_empty() {
        let kind = u32_(take(&mut b, 4)?);
        let layer = u32_(take(&mut b, 4)?);
        let top = f64_(take(&mut b, 8)?);
        let a = f64_(take(&mut b, 8)?);
        let n = u32_(take(&mut b, 4)?) as usize;
        let pts = take(&mut b, n * 4)?
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        out.push(Path { kind, layer, top, a, pts });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> Tool {
        Tool {
            name: name.into(),
            diameter: 6.0,
            feedrate: 1200.0,
            plunge_feed: f64::NAN,
            rpm: 18000.0,
            ramp_angle: f64::NAN,
            change: "M0 ".into(),
        }
    }
    fn job(rough: bool, finish: bool) -> Job {
        let texts = [
            ("c3d.gcHead", "3D job {name}"),
            ("gc.tool", "tool {name} D{d}"),
            ("gc.toolChange", "change to {i}: {name}"),
            ("c3d.gcLayer", "layer Z{z}"),
        ];
        Job {
            name: "relief".into(),
            rough: rough.then(|| Op {
                tool: tool("flat"),
                allowance: 0.3,
                step_down: 2.0,
            }),
            finish: finish.then(|| Op {
                tool: tool("ball"),
                allowance: 0.0,
                step_down: 1.0,
            }),
            engrave: None,
            cutout: None,
            texts: texts.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            spindle: "M3".into(),
            tool_table: false,
            default_plunge: 300.0,
            rotary: String::new(),
        }
    }
    fn path(kind: u32, layer: u32, pts: &[[f32; 3]]) -> Path {
        Path {
            kind,
            layer,
            top: 0.0,
            a: f64::NAN,
            pts: pts.iter().flatten().copied().collect(),
        }
    }

    #[test]
    fn writes_only_changed_axes_and_changes_tool_between_ops() {
        let paths = vec![
            path(0, 0, &[[0.0, 0.0, -2.0], [10.0, 0.0, -2.0], [10.0, 5.0, -2.0]]),
            path(1, 0, &[[0.0, 0.0, -1.0], [10.0, 0.0, -1.5]]),
        ];
        let g = gcode(&paths, &job(true, true));
        assert!(g.starts_with("(3D job relief)\nG21 (gc.unitMm)\n"));
        assert!(g.contains("(layer Z-2.00)\n"));
        assert!(g.contains("G1 X10.000 F1200\nG1 Y5.000\n"), "{g}");
        assert!(g.contains("M0 (change to 2: ball)\n"));
        assert!(g.contains("G4 P2"));
        assert!(g.ends_with("G0 X0 Y0 (gc.park)\nM30 (gc.end)\n"));
        // nur Schlichten: kein Wechsel
        let g = gcode(&paths[1..], &job(true, true));
        assert!(!g.contains("change to"));
    }

    #[test]
    fn ramp_ends_at_depth_on_the_start_point() {
        let mut j = job(true, false);
        j.rough.as_mut().unwrap().tool.ramp_angle = 3.0;
        let mut p = path(0, 0, &[[0.0, 0.0, -4.0], [30.0, 0.0, -4.0]]);
        p.top = 0.0;
        let g = gcode(&[p], &j);
        // Rampe hin und her, dann am Start auf −4
        let lines: Vec<&str> = g.lines().collect();
        let i = lines.iter().position(|l| l.starts_with("G1") && l.contains("F300")).unwrap();
        // 3° bei 5 mm Tiefe auf 30 mm Stück: zwei Hin-und-Her, erster Halt 1,25 mm tiefer als die Anfahrhöhe 1
        assert_eq!(lines[i], "G1 X30.000 Z-0.250 F300");
        assert!(lines.iter().any(|l| *l == "G1 X0.000 Z-4.000"));
        assert!(g.contains("G1 X30.000 F1200"));
    }

    #[test]
    fn engraving_is_its_own_tool_after_finishing() {
        let mut j = job(false, true);
        j.texts.insert("c3d.gcEngrave".into(), "engrave {d} deep".into());
        j.engrave = Some(Op { tool: tool("vbit"), allowance: 0.4, step_down: 0.2 });
        let mut e = path(2, 0, &[[1.0, 1.0, -3.4], [5.0, 1.0, -3.6]]);
        e.top = -3.0;
        let paths = vec![path(1, 0, &[[0.0, 0.0, -1.0], [10.0, 0.0, -1.5]]), e];
        let g = gcode(&paths, &j);
        assert!(g.contains("M0 (change to 2: vbit)
"), "{g}");
        assert!(g.contains("(engrave 0.4 deep)
"), "{g}");
        // Gravieren nach dem Schlichten; ohne Gravierbahnen kein Wechsel
        assert!(g.find("(engrave").unwrap() > g.find("ball").unwrap());
        assert!(!gcode(&paths[..1], &j).contains("vbit"));
        let s = stats(&paths, f64::NAN, 1000.0, 2000.0, f64::NAN);
        assert!((s[1] - (paths[0..1].iter().map(path_len).sum::<f64>() + 4.0f64.hypot(0.2)) / 1000.0).abs() < 1e-6);
    }

    #[test]
    fn stats_and_binary_paths() {
        let paths = vec![
            path(0, 0, &[[0.0, 0.0, 0.0], [3.0, 4.0, 0.0]]),
            path(1, 0, &[[0.0, 0.0, 0.0], [0.0, 0.0, 12.0]]),
        ];
        let s = stats(&paths, 1000.0, f64::NAN, f64::NAN, f64::NAN);
        assert_eq!(s[0], 0.005);
        assert_eq!(s[1], 0.012);
        assert!((s[2] - (5.0 / 1000.0 + 12.0 / 600.0 + 0.1)).abs() < 1e-12);
        let mut b = vec![];
        b.extend(1u32.to_le_bytes());
        b.extend(7u32.to_le_bytes());
        b.extend(0.5f64.to_le_bytes());
        b.extend(f64::NAN.to_le_bytes());
        b.extend(1u32.to_le_bytes());
        b.extend(2.5f32.to_le_bytes());
        let p = read_paths(&b).unwrap();
        assert_eq!((p[0].kind, p[0].layer, p[0].top, p[0].pts.clone()), (1, 7, 0.5, vec![2.5]));
        assert!(read_paths(&b[..b.len() - 1]).is_err());
    }
}
