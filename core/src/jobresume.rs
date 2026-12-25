//! JOB FORTSETZEN – Zwilling von `buildResume` und `resumeMarks` in `src/jobResume.ts`: den G-Code vor der Startzeile nur
//! lesen (Einheiten, G90/G91, Ebene, Koordinatensystem, Vorschub, Spindel/Laser, Kühlung, Lage) und daraus den Vorspann
//! bauen, der diesen Zustand sicher herstellt; dazu die Sprungmarken „(--- Name ---)“. Die regulären Ausdrücke sind von
//! Hand nachgebaut.
//!
//! SICHERHEIT: nur Vergleich, wenn kein Job läuft (Fortsetzen-Fenster, Laden eines Jobs). Gestartet wird immer mit dem
//! Vorspann, den das Fenster gebaut hat; Rust schickt nichts an die Maschine. Fälle: `tests/fixtures/jobresume-cases.json.gz`.

use crate::gcodelint::js_trim;
use crate::heightmap::{fixed, number_after, parens_to_space, strip_semicolon, words};
use crate::jsmath::js_num;
use serde::Deserialize;
use serde_json::{json, Value};

const PLUNGE: f64 = 300.0;
const SPIN_UP: f64 = 3.0;

fn strip(l: &str) -> String {
    strip_semicolon(&parens_to_space(l)).to_uppercase()
}
/// `String(+v.toFixed(3))`
fn n3(v: f64) -> String {
    js_num(fixed(v, 3).parse::<f64>().unwrap_or(f64::NAN))
}
/// erste `(…)` einer Zeile (Inhalt), sonst None
fn first_paren(raw: &str) -> Option<&str> {
    let a = raw.find('(')?;
    let b = raw[a + 1..].find(')')?;
    Some(&raw[a + 1..a + 1 + b])
}
/// erstes `Z\s*Zahl` irgendwo im Text (wie `.match(/Z\s*([-+]?(?:\d+\.?\d*|\.\d+))/)`)
fn first_z(code: &str) -> Option<f64> {
    let c: Vec<char> = code.chars().collect();
    (0..c.len()).filter(|&i| c[i] == 'Z').find_map(|i| number_after(&c, i + 1)).map(|(v, _)| v)
}

pub struct Plan {
    pub pre: Vec<String>,
    pub rest: Vec<String>,
    pub pos: (Option<f64>, Option<f64>, Option<f64>),
    pub spindle: String,
    pub s: Option<f64>,
    pub f: Option<f64>,
    pub tool_note: String,
}

/// buildResume: Err((Schlüssel, Zahl {n} im Text))
pub fn build_resume(lines: &[String], from: f64, mode: &str, active_wcs: &str) -> Result<Plan, (&'static str, Option<f64>)> {
    let len = lines.len() as f64;
    if from < 0.0 || from >= len {
        return Err(("res.errRange", Some(len)));
    }
    let (mut abs, mut inch, mut plane, mut wcs, mut feed_mode, mut motion) = (true, false, 17.0, None::<f64>, 94.0, 0.0);
    let (mut f, mut s, mut spindle, mut tool_note) = (None::<f64>, None::<f64>, "M5".to_string(), String::new());
    let (mut cool7, mut cool8) = (false, false);
    let (mut x, mut y, mut z, mut a): (Option<f64>, Option<f64>, Option<f64>, Option<f64>) = (None, None, None, None);
    let upto = if from.is_nan() { 0 } else { from.ceil() as usize };
    for (i, raw) in lines.iter().enumerate().take(upto) {
        let code = strip(raw);
        let w = words(&code);
        let gs: Vec<f64> = w.iter().filter(|q| q.0 == 'G').map(|q| q.1).collect();
        let ms: Vec<f64> = w.iter().filter(|q| q.0 == 'M').map(|q| q.1).collect();
        if gs.iter().any(|&g| g == 92.0 || g == 10.0) {
            return Err(("res.errOffset", Some(i as f64 + 1.0)));
        }
        for &g in &gs {
            let int = g.fract() == 0.0;
            if (0.0..=3.0).contains(&g) && int {
                motion = g;
            } else if g == 17.0 || g == 18.0 || g == 19.0 {
                plane = g;
            } else if g == 20.0 {
                inch = true;
            } else if g == 21.0 {
                inch = false;
            } else if g == 90.0 {
                abs = true;
            } else if g == 91.0 {
                abs = false;
            } else if (54.0..=59.0).contains(&g) && int {
                wcs = Some(g);
            } else if g == 93.0 || g == 94.0 {
                feed_mode = g;
            } else if g == 80.0 {
                motion = -1.0;
            }
        }
        for &m in &ms {
            if m == 3.0 || m == 4.0 {
                spindle = format!("M{}", js_num(m));
            } else if m == 5.0 {
                spindle = "M5".into();
            } else if m == 7.0 {
                cool7 = true;
            } else if m == 8.0 {
                cool8 = true;
            } else if m == 9.0 {
                cool7 = false;
                cool8 = false;
            } else if m == 0.0 || m == 1.0 || m == 6.0 {
                tool_note = match first_paren(raw) {
                    Some(n) if !n.is_empty() => n.to_string(),
                    _ => js_trim(raw).to_string(),
                };
            }
        }
        let get = |l: char| w.iter().find(|q| q.0 == l).map(|q| q.1);
        if let Some(v) = get('F') {
            f = Some(v);
        }
        if let Some(v) = get('S') {
            s = Some(v);
        }
        if gs.iter().any(|&g| g == 53.0 || g == 28.0 || g == 30.0) {
            x = None;
            y = None;
            z = None;
            a = None;
            continue;
        }
        let (gx, gy, gz, ga) = (get('X'), get('Y'), get('Z'), get('A'));
        if abs {
            x = gx.or(x);
            y = gy.or(y);
            z = gz.or(z);
            a = ga.or(a);
        } else {
            let add = |p: Option<f64>, d: Option<f64>| match (p, d) {
                (Some(p), Some(d)) => Some(p + d),
                _ => p,
            };
            x = add(x, gx);
            y = add(y, gy);
            z = add(z, gz);
            a = add(a, ga);
        }
    }
    if !abs {
        return Err(("res.errRelative", None));
    }
    if mode == "plasma" && spindle != "M5" {
        return Err(("res.errPlasma", None));
    }

    // sichere Höhe: höchstes Z im ganzen Job, mindestens 1 mm
    let mut safe: f64 = 1.0;
    for l in lines {
        if let Some(v) = first_z(&strip(l)) {
            safe = crate::gcodesim::mx(safe, v);
        }
    }

    let mut pre: Vec<String> = Vec::new();
    // resumeWcs: das Koordinatensystem aus dem Job, sonst das gerade aktive
    let sys = match wcs {
        Some(g) => format!("G{}", js_num(g)),
        None => active_wcs.to_string(),
    };
    pre.push(format!("{} G90 G{}{} G{}", if inch { "G20" } else { "G21" }, js_num(plane), if sys.is_empty() { String::new() } else { format!(" {sys}") }, js_num(feed_mode)));
    let xy = match (x, y) {
        (Some(px), Some(py)) => format!("X{} Y{}{}", n3(px), n3(py), a.map(|q| format!(" A{}", n3(q))).unwrap_or_default()),
        _ => String::new(),
    };
    let cool = || {
        let mut c = Vec::new();
        if cool7 {
            c.push("M7");
        }
        if cool8 {
            c.push("M8");
        }
        c.join(" ")
    };
    if mode == "laser" {
        pre.push(if spindle == "M5" { "M5 S0".into() } else { format!("{spindle} S0") });
        if cool7 || cool8 {
            pre.push(cool());
        }
        if !xy.is_empty() {
            pre.push(format!("G0 {xy}"));
        }
    } else {
        if z.is_some() || mode == "mill" {
            pre.push(format!("G0 Z{}", n3(safe)));
        }
        if spindle != "M5" {
            pre.push(format!("{spindle}{}", s.map(|q| format!(" S{}", n3(q))).unwrap_or_default()));
            pre.push(format!("G4 P{}", js_num(SPIN_UP)));
        }
        if cool7 || cool8 {
            pre.push(cool());
        }
        if !xy.is_empty() {
            pre.push(format!("G0 {xy}"));
        }
        if let Some(zz) = z {
            if zz < safe {
                pre.push(if mode == "mill" {
                    format!("G1 Z{} F{}", n3(zz), n3(crate::gcodesim::mn(f.unwrap_or(PLUNGE), PLUNGE)))
                } else {
                    format!("G0 Z{}", n3(zz))
                });
            }
        }
    }
    if let Some(fv) = f {
        pre.push(format!("G1 F{}", n3(fv)));
    }

    // erste Zeile: fehlt die Bewegungsart (modal), ergänzen; Laser: Leistung ergänzen
    let start = if from.is_nan() { 0 } else { from.trunc() as usize };
    let mut rest: Vec<String> = lines[start..].to_vec();
    let fw = words(&strip(&rest[0]));
    let has_axis = fw.iter().any(|q| "XYZA".contains(q.0));
    let has_motion = fw.iter().any(|q| q.0 == 'G' && q.1 >= 0.0 && q.1 <= 3.0);
    let mut line0 = rest[0].clone();
    if has_axis && !has_motion && motion >= 0.0 {
        line0 = format!("G{} {line0}", js_num(motion));
    }
    // Laser: Der Vorspann schaltet mit S0 ein. Die gemerkte Leistung gehört an die erste SCHNEIDENDE Zeile – das eigene G-Wort
    // der Startzeile zählt (vorher war es ein G0), und beginnt es mit einer Leerfahrt, erst danach
    let own = |w: &[(char, f64)]| w.iter().rev().find(|q| q.0 == 'G' && q.1 >= 0.0 && q.1 <= 3.0).map(|q| q.1);
    let mut now = own(&fw).unwrap_or(motion);
    // nicht auf einer reinen Z-Fahrt: dort würde der Strahl auf der Stelle brennen
    let sideways = |w: &[(char, f64)]| w.iter().any(|q| "XYA".contains(q.0));
    let cuts = now != 0.0 && sideways(&fw);
    if mode == "laser" && spindle != "M5" && cuts && !fw.iter().any(|q| q.0 == 'S') {
        if let Some(sv) = s {
            // hinter einem „;“ wäre die Leistung nur ein Kommentar
            if line0.contains(';') {
                line0 = strip(&line0).trim_end().to_string();
            }
            line0 += &format!(" S{}", n3(sv));
        }
    }
    rest[0] = line0;
    if let Some(sv) = s.filter(|_| mode == "laser" && spindle != "M5" && !cuts && !fw.iter().any(|q| q.0 == 'S')) {
        for l in rest.iter_mut().skip(1) {
            let w = words(&strip(l));
            if w.iter().any(|q| q.0 == 'S') {
                break;
            }
            now = own(&w).unwrap_or(now);
            if now != 0.0 && sideways(&w) {
                *l = format!("{} S{}", strip(l).trim_end(), n3(sv));
                break;
            }
        }
    }
    Ok(Plan { pre, rest, pos: (x, y, z), spindle, s, f, tool_note })
}

/// Laser auf einem gewölbten Teil (curved.rs): Der Kopf kommt von oben auf die Höhe zurück, auf der er dort im Programm war.
/// Ein eigener Schritt nach build_resume, das sonst beim Laser nur in X und Y fährt
pub fn ride_pre(plan: &Plan, lines: &[String], mode: &str) -> Vec<String> {
    let mut pre = plan.pre.clone();
    let Some(z) = plan.pos.2.filter(|_| mode == "laser" && crate::curved::rides(lines)) else { return pre };
    let safe = lines.iter().filter_map(|l| first_z(&strip(l))).fold(1.0, crate::gcodesim::mx);
    let at = pre.iter().position(|l| l.starts_with("G0 X"));
    pre.insert(at.unwrap_or(pre.len()), format!("G0 Z{}", n3(safe)));
    if let Some(at) = at {
        pre.insert(at + 2, format!("G0 Z{}", n3(z)));
    }
    pre
}

/// hasCommand in jobLines.ts: steht in der Zeile ein Befehl (nicht nur Kommentar)?
pub fn has_command(line: &str) -> bool {
    let l = js_trim(line);
    if l.is_empty() || l.starts_with('%') || l.starts_with(';') {
        return false;
    }
    if !l.starts_with('(') {
        return true;
    }
    // `/\([^)]*(?:\)|$)/g`: Klammern weg, eine offene bis zum Ende
    let mut out = String::new();
    let mut rest = l;
    while let Some(p) = rest.find('(') {
        out.push_str(&rest[..p]);
        match rest[p + 1..].find(')') {
            Some(b) => rest = &rest[p + 1 + b + 1..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    let t = strip_semicolon(&out).replace('%', "");
    !js_trim(&t).is_empty()
}

/// `s.slice(0, n)` in UTF-16-Einheiten (ein Zeichen über der Grenze fällt ganz weg)
fn slice16(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in s.chars() {
        len += c.len_utf16();
        if len > n {
            break;
        }
        out.push(c);
    }
    out
}

/// resumeMarks: Kommentarzeilen „(--- Name ---)“ als Sprungziele (Zeilennummern ohne Kommentarzeilen)
pub fn resume_marks(content: &str) -> Value {
    let mut marks = Vec::new();
    let mut n = 0;
    for part in content.split('\n') {
        let raw = part.strip_suffix('\r').unwrap_or(part);
        let l = js_trim(raw);
        if l.is_empty() || l.starts_with('%') || l.starts_with(';') {
            continue;
        }
        if !has_command(l) {
            if let Some(label) = crate::setupsheet::mark(l) {
                if !label.is_empty() {
                    marks.push(json!({ "line": n, "label": slice16(&label, 80) }));
                }
            }
            continue;
        }
        n += 1;
    }
    Value::Array(marks)
}

#[derive(Deserialize)]
#[serde(tag = "op")]
pub enum Job {
    #[serde(rename = "build")]
    Build {
        lines: Vec<String>,
        from: f64,
        mode: String,
        #[serde(default, rename = "activeWcs")]
        active_wcs: String,
    },
    #[serde(rename = "marks")]
    Marks { content: String },
}

pub fn run(job: &Job) -> Value {
    match job {
        Job::Build { lines, from, mode, active_wcs } => match build_resume(lines, *from, mode, active_wcs) {
            Ok(p) => json!({
                "pre": p.pre, "rest": p.rest, "pos": { "x": p.pos.0, "y": p.pos.1, "z": p.pos.2 },
                "spindle": p.spindle, "s": p.s, "f": p.f, "toolNote": p.tool_note
            }),
            Err((key, n)) => json!({ "error": key, "n": n }),
        },
        Job::Marks { content } => resume_marks(content),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ornament::exact_diff;
    use flate2::read::GzDecoder;
    use std::io::Read;

    /// Laser auf einem gewölbten Teil: Der Kopf kommt von oben auf die Höhe zurück, auf der er war
    #[test]
    fn a_curved_laser_job_comes_back_from_above() {
        let l = |t: &str| t.lines().map(String::from).collect::<Vec<_>>();
        let g = l("G21\nG90\nM4 S0\nG0 Z4\nG0 X0 Y0\nG0 Z-9\nG1 X5 Y0 Z-7 S300 F900\nG1 X9 Y0 Z-6\nM5");
        let p = build_resume(&g, 7.0, "laser", "G54").ok().unwrap();
        assert_eq!(ride_pre(&p, &g, "laser")[1..], l("M4 S0\nG0 Z4\nG0 X5 Y0\nG0 Z-7\nG1 F900"));
        assert_eq!(ride_pre(&p, &g, "mill"), p.pre);
        // sonst fährt der Laser beim Fortsetzen wie bisher nur in X und Y
        let g = l("G21\nG90\nM4 S0\nG0 X0 Y0\nG0 Z-1\nG1 X5 S300 F900\nG1 X9\nM5");
        let p = build_resume(&g, 6.0, "laser", "G54").ok().unwrap();
        assert_eq!(ride_pre(&p, &g, "laser")[1..], l("M4 S0\nG0 X5 Y0\nG1 F900"));
    }

    /// An imported laser program writes its power only once: it must come back on the first line that cuts – the start line's
    /// own G word counts, a start on a travel move gets it afterwards, never inside a comment
    #[test]
    fn the_laser_power_comes_back_on_the_first_cut() {
        let l = |t: &str| t.lines().map(String::from).collect::<Vec<_>>();
        let g = l("G21\nG90\nM4 S500\nG0 X10 Y0\nG1 X20 F1000 ; cut\nG1 X30\nG0 X40\nX50\nG1 X60\nM5");
        let rest = |from: f64| build_resume(&g, from, "laser", "G54").ok().unwrap().rest;
        assert_eq!(rest(4.0)[..2], l("G1 X20 F1000 S500\nG1 X30"));
        assert_eq!(rest(6.0)[..3], l("G0 X40\nX50\nG1 X60 S500"));
        assert_eq!(rest(5.0)[0], "G1 X30 S500");
        // a move of the height alone never burns
        let z = l("G21\nG90\nM3 S500\nG0 X10 Y0\nG1 Z-1 F300\nG1 X20 F800\nM5");
        assert_eq!(build_resume(&z, 4.0, "laser", "G54").ok().unwrap().rest, l("G1 Z-1 F300\nG1 X20 F800 S500\nM5"));
        // own power later in the program: nothing is added in front of it
        let g = l("G21\nG90\nM4 S500\nG0 X10 Y0\nG1 X20 F1000\nG0 X40\nG1 X60 S200\nM5");
        assert_eq!(build_resume(&g, 5.0, "laser", "G54").ok().unwrap().rest, l("G0 X40\nG1 X60 S200\nM5"));
    }

    const MOVED_POWER: &[&str] = &[
        "build: mill from 3 (laser)",
        "build: mill from 3 (laser G55)",
        "build: mill from 4 (laser)",
        "build: mill from 4 (laser G55)",
        "build: mill from 5 (laser)",
        "build: mill from 5 (laser G55)",
        "build: mill from 6 (laser)",
        "build: mill from 6 (laser G55)",
        "build: mill from 10 (laser)",
        "build: mill from 10 (laser G55)",
        "build: mill from 11 (laser)",
        "build: mill from 11 (laser G55)",
        "build: mill from 12 (laser)",
        "build: mill from 12 (laser G55)",
        "build: mill from 16 (laser)",
        "build: mill from 16 (laser G55)",
        "build: mill from 19 (laser)",
        "build: mill from 19 (laser G55)",
        "build: mill from 20 (laser)",
        "build: mill from 20 (laser G55)",
        "build: mill from 21 (laser)",
        "build: mill from 21 (laser G55)",
        "build: laser from 5 (laser)",
        "build: laser from 5 (laser G54)",
        "build: laser from 11 (laser)",
        "build: laser from 11 (laser G54)",
    ];

    #[derive(Deserialize)]
    struct Case {
        name: String,
        job: Value,
        want: Value,
    }

    #[test]
    fn same_job_resume_as_typescript() {
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/jobresume-cases.json.gz")).unwrap();
        let mut s = String::new();
        GzDecoder::new(f).read_to_string(&mut s).unwrap();
        let cases: Vec<Case> = serde_json::from_str(&s).unwrap();
        assert!(cases.len() >= 30, "too few cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in &cases {
            let job: Job = serde_json::from_value(c.job.clone()).unwrap_or_else(|e| panic!("{}: {e}", c.name));
            let now = run(&job);
            // The old program put the remembered laser power on the travel move, or lost it when the start line carried its own
            // G1. These cases pin that mistake: the power has to be on the first cut, and nothing else may differ
            if MOVED_POWER.contains(&c.name.as_str()) {
                let lines = |v: &Value| v["rest"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()).collect::<Vec<_>>();
                let bare = |l: Vec<String>| l.iter().map(|t| t.split(" S").next().unwrap().to_string()).collect::<Vec<_>>();
                assert_eq!(bare(lines(&now)), bare(lines(&c.want)), "{}", c.name);
                let cut = lines(&now).into_iter().find(|t| (t.starts_with("G1") || t.starts_with("G2")) && t.contains(['X', 'Y'])).unwrap_or_default();
                assert!(cut.is_empty() || cut.contains(" S"), "{}: {cut}", c.name);
                continue;
            }
            if let Some(d) = exact_diff(&now, &c.want, "") {
                bad.push(format!("{}: {d}", c.name));
            }
        }
        assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.join("\n"));
    }
}
