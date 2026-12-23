//! FRÄSEN UND LASERN IN EINEM AUFTRAG – die Regeln, ohne Fenster (Bedienung: laserstepui.rs).
//!
//! Eine Fräse mit Laser-Kopf neben der Spindel macht ein Teil in zwei Schritten: erst fräsen, dann lasern, mit demselben
//! Nullpunkt. Formen für den Laser tragen `laserPart`. Dazu tragen sie `noMill`: So fräst sie auch ein älteres CNC Craft nie,
//! und jede Stelle, die „nicht fräsen“ kennt, lässt sie ohne weiteres Zutun weg. Zeigt das Bett Schritt 2
//! (project::laser_step), verhält es sich wie ein Laser-Bett, in dem nur diese Formen gefertigt werden.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – nicht an einer echten Maschine ausprobiert:
//!  - Es gibt nie EIN Programm für beides: `$32` lässt sich nur im Stillstand umstellen, und ohne Laser-Modus bliebe der
//!    Strahl auf Eilfahrten an. Jeder Schritt ist ein eigener Job mit eigenem Klick auf „Start“.
//!  - Nichts fängt von selbst an. Auch das Umstellen der Maschine ist ein eigener Klick, vorher geht die Spindel aus (M5),
//!    danach werden die Einstellungen neu gelesen.
//!  - Schritt 2 startet nur, wenn die Steuerung selbst meldet, dass der Laser-Modus an ist und der S-Höchstwert passt.
//!    Unbekannt heißt nein.
//!  - Z fährt nie unter die Starthöhe, die Spindel führe mit nach unten: „Z je Durchgang“ wirkt in Schritt 2 nicht
//!    (lasergcode::Job::z_fixed). Den Fokus stellt der Nutzer ein, nur die Fokus-Leiter fährt hoch und wieder zurück.
use crate::settings::Settings;
use crate::shapes::truthy;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};

/// Merker an der Form: macht der Laser in Schritt 2
pub const FLAG: &str = "laserPart";
const NO_MILL: &str = "noMill";
/// Einstellungen: Versatz des Laser-Kopfs, Werkzeugnummern der Ausgänge (FluidNC)
pub const KEY: &str = "cnc_craft_mill_laser";
/// weiter sitzt kein Laser neben der Spindel (mm)
pub const MAX_OFF: f64 = 500.0;

/// Macht der Laser in Schritt 2 diese Form?
pub fn flag(s: &Value) -> bool {
    truthy(s.get(FLAG))
}

/// Gehört die Form nicht zu dem, was gerade gefertigt wird? `step2` = ein Fräs-Bett zeigt den Laser-Schritt
pub fn not_here(step2: bool, mode: &str, s: &Value) -> bool {
    let laser = flag(s);
    match (step2, mode) {
        (true, _) => !laser,
        // das ganze Bett ist inzwischen ein Laser-Bett: dann gehören sie dazu
        (false, "laser") => truthy(s.get(NO_MILL)) && !laser,
        _ => truthy(s.get(NO_MILL)) || laser,
    }
}

/// Gehört die Form zu dem, was das aktive Bett gerade zeigt? In Schritt 2 nur die für den Laser, sonst alle
pub fn here(p: &crate::project::Project, s: &Value) -> bool {
    !p.laser_step() || flag(s)
}

/// Farbe der Formen für den Laser, solange das Bett Schritt 1 zeigt
pub const COLOR: [u8; 4] = [0xff, 0x6e, 0xc7, 255];

/// Formen, bei denen der Haken gehen soll: keine Sperrzonen, keine Skizzen eines 3D-Körpers
pub fn can(s: &Value) -> bool {
    !truthy(s.get("keepOut")) && (flag(s) || !truthy(s.get(NO_MILL)))
}

fn set(s: &mut Value, on: bool) -> bool {
    if !can(s) || flag(s) == on {
        return false;
    }
    let Some(o) = s.as_object_mut() else { return false };
    if on {
        o.insert(FLAG.into(), json!(true));
        o.insert(NO_MILL.into(), json!(true));
    } else {
        o.shift_remove(FLAG);
        o.shift_remove(NO_MILL);
    }
    true
}

/// Haken „Mit dem Laser“ für die Auswahl; gibt die Zahl der geänderten Formen
pub fn mark(shapes: &mut [Value], sel: &BTreeSet<usize>, on: bool) -> usize {
    sel.iter().filter(|&&i| shapes.get_mut(i).is_some_and(|s| set(s, on))).count()
}

/// Nach einer Änderung (`before` = Formen davor): Ersetzt der Schritt Formen (Text ändern, Verbinden, Teilen, Muster), macht
/// das Neue dieselbe Maschine wie das Alte – sonst würde ein Laser-Text nach einem Tippfehler gefräst. Was in Schritt 2 ganz
/// neu dazukommt, ist für den Laser
pub fn settle(shapes: &mut [Value], before: &[Value], step2: bool) {
    if !step2 && !before.iter().any(flag) {
        return;
    }
    let id = |s: &Value| s.get("id").and_then(Value::as_str).map(String::from);
    let had: BTreeSet<String> = before.iter().filter_map(id).collect();
    let new: Vec<usize> = (0..shapes.len()).filter(|&i| id(&shapes[i]).is_some_and(|k| !had.contains(&k))).collect();
    if new.is_empty() {
        return;
    }
    let now: HashMap<String, &Value> = shapes.iter().filter_map(|s| Some((id(s)?, s))).collect();
    let makes = |s: &&Value| flag(s) || can(s);
    // zuerst zählt, was verschwunden ist, sonst das, was sich in diesem Schritt geändert hat
    let mut from: Vec<bool> = before.iter().filter(makes).filter(|s| id(s).is_some_and(|k| !now.contains_key(&k))).map(flag).collect();
    if from.is_empty() {
        from = before.iter().filter(makes).filter(|s| id(s).and_then(|k| now.get(&k).copied()).is_some_and(|n| n != *s)).map(flag).collect();
    }
    let laser = match (from.iter().all(|f| *f), from.iter().any(|f| *f)) {
        _ if from.is_empty() => step2,
        (true, _) => true,
        (_, false) => false,
        _ => step2,
    };
    if laser {
        for i in new {
            set(&mut shapes[i], true);
        }
    }
}

/// Formen je Schritt, die gefertigt werden: (Fräse, Laser)
pub fn counts(shapes: &[Value]) -> (usize, usize) {
    let mut n = (0, 0);
    for s in shapes.iter().filter(|s| crate::drawlayers::made(s) && !truthy(s.get("keepOut"))) {
        if flag(s) {
            n.1 += 1;
        } else if !truthy(s.get(NO_MILL)) {
            n.0 += 1;
        }
    }
    n
}

// ------------------------------------------------------------------ Laser-Kopf

/// Der Laser-Kopf an der Fräse
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Head {
    /// so weit sitzt der Laserpunkt neben der Fräser-Mitte (mm, in Richtung der Achsen)
    pub off: [f64; 2],
    /// FluidNC: `tool_num` des Laser-Ausgangs bzw. der Spindel in der config.yaml
    pub tool: Option<u32>,
    pub spindle: Option<u32>,
}

impl Head {
    pub fn parse(raw: Option<&str>) -> Head {
        let v: Value = raw.and_then(|r| serde_json::from_str(r).ok()).unwrap_or(Value::Null);
        let mm = |k: &str| v.get(k).and_then(Value::as_f64).filter(|n| n.is_finite() && n.abs() <= MAX_OFF).unwrap_or(0.0);
        let num = |k: &str| v.get(k).and_then(Value::as_u64).filter(|n| *n <= 99_999_999).map(|n| n as u32);
        Head { off: [mm("x"), mm("y")], tool: num("tool"), spindle: num("spindle") }
    }
    pub fn load(st: &Settings) -> Head {
        Head::parse(st.get(KEY).as_deref())
    }
    pub fn stored(&self) -> String {
        json!({ "x": self.off[0], "y": self.off[1], "tool": self.tool, "spindle": self.spindle }).to_string()
    }
    /// Versatz aus zwei Lagen der Maschine über derselben Marke: erst der Fräser, dann der Laserpunkt. None = zu weit
    pub fn measured(cutter: [f64; 2], dot: [f64; 2]) -> Option<[f64; 2]> {
        let r = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
        let o = [r(cutter[0] - dot[0]), r(cutter[1] - dot[1])];
        o.iter().all(|v| v.is_finite() && v.abs() <= MAX_OFF).then_some(o)
    }
}

// ------------------------------------------------------------------ Maschine umstellen

/// Was die Steuerung über sich meldet
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tool {
    Unknown,
    Mill,
    Laser,
}

fn number(s: &HashMap<String, String>, k: &str) -> Option<f64> {
    s.get(k).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
}

/// `$32` der Steuerung (bei FluidNC folgt es dem aktiven Ausgang)
pub fn tool_now(s: &HashMap<String, String>) -> Tool {
    match number(s, "$32") {
        Some(1.0) => Tool::Laser,
        Some(0.0) => Tool::Mill,
        _ => Tool::Unknown,
    }
}

/// S-Höchstwert der Steuerung, wenn sie im Laser-Modus ist – sonst gehört `$30` (bei FluidNC) zur Spindel
pub fn board_max(s: &HashMap<String, String>) -> Option<f64> {
    (tool_now(s) == Tool::Laser).then(|| number(s, "$30")).flatten().filter(|v| *v > 0.0)
}

/// Zeilen, die die Maschine umstellen. `off` = Spindel aus, wie der Knopf im Reiter „Werkzeug“. Err = Text-Schlüssel
pub fn switch_lines(laser: bool, fluid: bool, h: &Head, off: &[String]) -> Result<Vec<String>, &'static str> {
    let mut out = off.to_vec();
    if fluid {
        // M61 stellt den Ausgang um, ohne einen Werkzeugwechsel zu fahren (M6 riefe das Wechsel-Makro)
        let n = if laser { h.tool } else { h.spindle }.ok_or("lst.needNumber")?;
        if h.tool == h.spindle {
            return Err("lst.sameNumber");
        }
        out.push(format!("M61 Q{n}"));
    } else {
        out.push(format!("$32={}", u8::from(laser)));
    }
    Ok(out)
}

/// Warum Schritt 2 nicht starten darf: Text-Schlüssel, dazu Wert der Steuerung und des Programms. None = in Ordnung
pub fn refused(s: &HashMap<String, String>, s_max: f64) -> Option<(&'static str, f64, f64)> {
    match tool_now(s) {
        Tool::Mill => return Some(("lst.no.mode", 0.0, s_max)),
        Tool::Unknown => return Some(("lst.no.unknown", 0.0, s_max)),
        Tool::Laser => {}
    }
    let board = number(s, "$30").unwrap_or(0.0);
    ((board - s_max).abs() > 0.5).then_some(("lst.no.max", board, s_max))
}

// ------------------------------------------------------------------ Versatz im Programm

/// Vermerk vorn im Programm: Die Simulation zeigt damit den Laserpunkt statt der Spindel
const NOTE: &str = "(laser head X";

fn num(v: f64) -> String {
    let t = format!("{:.3}", v + 0.0);
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" { "0".into() } else { t.into() }
}

/// Programm für den Laser-Kopf: Er sitzt um `off` neben der Spindel, also fährt die Maschine um `off` weniger weit.
/// Nicht verschoben werden eigene Zeilen (zwischen `own` und `end`) und das Parken auf X0 Y0 nach dem letzten M5
pub fn shifted(text: &str, off: [f64; 2], own: &str, end: &str) -> String {
    if off == [0.0, 0.0] {
        return text.to_string();
    }
    let last = text.lines().enumerate().filter(|(_, l)| code(l).split_whitespace().any(|w| w == "M5")).map(|(i, _)| i).last().unwrap_or(usize::MAX);
    let mut out = format!("{NOTE}{} Y{})\n", num(off[0]), num(off[1]));
    let (mut skip, mut rel) = (false, false);
    for (i, l) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let c = code(l);
        // G90/G91 auch aus eigenen Zeilen mitlesen
        for w in c.split_whitespace() {
            match w {
                "G90" => rel = false,
                "G91" => rel = true,
                _ => {}
            }
        }
        let t = l.trim();
        if t == own {
            skip = true;
        }
        let park = i > last && c.split_whitespace().filter(|w| w.starts_with(['X', 'Y'])).eq(["X0", "Y0"]);
        if skip || rel || park {
            out.push_str(l);
        } else {
            out.push_str(&moved(l, off));
        }
        if t == end {
            skip = false;
        }
    }
    out
}

/// Schaltet das Programm den Kühlmittel-Ausgang (M8) ein?
pub fn switches_m8(text: &str) -> bool {
    text.lines().any(|l| {
        let c: String = code(l).split_whitespace().collect();
        c.match_indices('M').any(|(i, _)| {
            let n: String = c[i + 1..].chars().take_while(char::is_ascii_digit).collect();
            n.trim_start_matches('0') == "8"
        })
    })
}

/// Zeile ohne Kommentare, in Großbuchstaben
fn code(l: &str) -> String {
    crate::run::without_comments(l).to_ascii_uppercase()
}

/// X und Y einer Zeile verschieben; Kommentare bleiben, wie sie sind
fn moved(l: &str, off: [f64; 2]) -> String {
    let mut out = String::with_capacity(l.len() + 8);
    let b = l.as_bytes();
    let mut i = 0;
    while i < l.len() {
        let c = b[i];
        if c == b'(' {
            let e = l[i..].find(')').map_or(l.len(), |k| i + k + 1);
            out.push_str(&l[i..e]);
            i = e;
        } else if c == b';' {
            out.push_str(&l[i..]);
            break;
        } else if matches!(c, b'X' | b'Y' | b'x' | b'y') {
            let e = l[i + 1..].find(|ch: char| !(ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+'))).map_or(l.len(), |k| i + 1 + k);
            match l[i + 1..e].parse::<f64>() {
                Ok(v) => {
                    out.push(c as char);
                    out.push_str(&num(v - off[usize::from(c.eq_ignore_ascii_case(&b'y'))]));
                }
                Err(_) => out.push_str(&l[i..e]),
            }
            i = e;
        } else {
            let e = l[i..].char_indices().nth(1).map_or(l.len(), |(k, _)| i + k);
            out.push_str(&l[i..e]);
            i = e;
        }
    }
    out
}

/// Versatz eines Programms (aus dem Vermerk vorn), sonst 0 – nur zum Zeigen
pub fn note_of(text: &str) -> [f64; 2] {
    let read = || {
        let l = text.lines().take(40).find_map(|l| l.trim().strip_prefix(NOTE))?;
        let (x, y) = l.strip_suffix(')')?.split_once(" Y")?;
        let v = [x.parse::<f64>().ok()?, y.parse::<f64>().ok()?];
        v.iter().all(|v| v.is_finite() && v.abs() <= MAX_OFF).then_some(v)
    };
    read().unwrap_or([0.0, 0.0])
}

/// Grenzen des Programms für die Maschine: die Simulation zeigt den Laserpunkt, gefahren wird die Mitte der Spindel
pub fn spindle_bounds(b: &[f64; 6], text: &str) -> [f64; 6] {
    let off = note_of(text);
    let mut b = *b;
    for k in 0..2 {
        b[k] -= off[k];
        b[k + 3] -= off[k];
    }
    b
}

/// Bewegungen der Simulation um den Versatz verschieben: dahin, wo der Laserpunkt ist
pub fn show_dot(p: &mut crate::gcodesim::Program, off: [f64; 2]) {
    if off == [0.0, 0.0] || p.x0.is_empty() {
        return;
    }
    for (k, c) in [(0, &mut p.x0), (0, &mut p.x1), (1, &mut p.y0), (1, &mut p.y1)] {
        std::sync::Arc::make_mut(c).iter_mut().for_each(|v| *v += off[k] as f32);
    }
    for k in 0..2 {
        p.bounds[k] += off[k];
        p.bounds[k + 3] += off[k];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Laserpunkt außerhalb, Maschine im Bett: keine Warnung – und umgekehrt
    #[test]
    fn the_bed_check_looks_at_the_machine() {
        let shown = [40.0, -5.0, 0.0, 220.0, 125.0, 0.0];
        let text = "(laser head X40 Y-5)\nG21\n";
        assert_eq!(spindle_bounds(&shown, text), [0.0, 0.0, 0.0, 180.0, 130.0, 0.0]);
        assert_eq!(spindle_bounds(&[10.0, 0.0, 0.0, 50.0, 50.0, 0.0], text)[0], -30.0);
        assert_eq!(spindle_bounds(&shown, "G21\n"), shown);
    }

    fn s(v: Value) -> Value {
        v
    }
    fn set_of(kv: &[(&str, &str)]) -> HashMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn each_shape_belongs_to_one_step() {
        let mut l = vec![s(json!({"id": "a"})), s(json!({"id": "b"})), s(json!({"id": "sketch", "noMill": true})), s(json!({"id": "clamp", "keepOut": true}))];
        // nur b ist wählbar für den Laser: Skizze und Sperrzone nicht
        assert_eq!(mark(&mut l, &(1..4).collect(), true), 1);
        assert_eq!((l[1]["laserPart"].clone(), l[1]["noMill"].clone()), (json!(true), json!(true)));
        assert_eq!(counts(&l), (1, 1));
        let here = |step2, mode: &str| l.iter().filter(|x| !not_here(step2, mode, x)).map(|x| x["id"].as_str().unwrap()).collect::<Vec<_>>();
        assert_eq!(here(false, "mill"), ["a", "clamp"]);
        assert_eq!(here(true, "laser"), ["b"]);
        assert_eq!(here(false, "laser"), ["a", "b", "clamp"]);
        assert_eq!(here(false, "plasma"), ["a", "clamp"]);
        // und zurück: wieder eine gewöhnliche Form, die Skizze bleibt Skizze
        assert_eq!(mark(&mut l, &(0..4).collect(), false), 1);
        assert_eq!(l[1], json!({"id": "b"}));
        assert_eq!(l[2]["noMill"], json!(true));
    }

    #[test]
    fn new_shapes_in_step_two_are_for_the_laser() {
        let before = vec![json!({"id": "a"})];
        let mut l = vec![json!({"id": "a"}), json!({"id": "new"})];
        settle(&mut l, &before, true);
        assert!(!flag(&l[0]) && flag(&l[1]));
        // in Schritt 1 gehört Neues der Fräse
        let mut l = vec![json!({"id": "a"}), json!({"id": "new"})];
        settle(&mut l, &before, false);
        assert!(!flag(&l[1]));
    }

    /// Text geändert, verbunden oder geteilt: Das Ersetzte entscheidet, wer das Neue macht – in beiden Schritten
    #[test]
    fn what_replaces_a_shape_stays_with_its_machine() {
        let laser = |id: &str| json!({"id": id, "laserPart": true, "noMill": true});
        let mill = |id: &str| json!({"id": id});
        let run = |before: Vec<Value>, mut now: Vec<Value>, step2: bool| {
            settle(&mut now, &before, step2);
            now.iter().map(|s| flag(s) && truthy(s.get("noMill"))).collect::<Vec<_>>()
        };
        for step2 in [false, true] {
            assert_eq!(run(vec![mill("m"), laser("t")], vec![mill("m"), mill("t2"), mill("t3")], step2), [false, true, true], "Laser-Text geändert");
            assert_eq!(run(vec![mill("t"), laser("l")], vec![laser("l"), mill("t2")], step2), [true, false], "Fräs-Text geändert");
            // geteilt: ein Stück behält die Kennung
            let mut cut = laser("t");
            cut["points"] = json!([1]);
            assert_eq!(run(vec![mill("m"), laser("t")], vec![mill("m"), cut, mill("t2")], step2), [false, true, true], "Laser-Form geteilt");
            let mut cut = mill("t");
            cut["points"] = json!([1]);
            assert_eq!(run(vec![laser("l"), mill("t")], vec![laser("l"), cut, mill("t2")], step2), [true, false, false], "Fräs-Form geteilt");
        }
        // die Skizze eines Körpers und Sperrzonen entscheiden nicht mit, und Sperrzonen werden nie Laser-Teile
        let sketch = json!({"id": "s", "noMill": true});
        assert_eq!(run(vec![sketch.clone(), laser("t")], vec![mill("t2"), json!({"id": "k", "keepOut": true})], false), [true, false]);
        assert_eq!(run(vec![sketch], vec![mill("x")], false), [false]);
    }

    /// Auch wenn einmal nur der Laser-Merker übrig ist: gefräst wird die Form nicht
    #[test]
    fn a_laser_shape_is_never_milled() {
        assert!(not_here(false, "mill", &json!({"id": "l", "laserPart": true})));
    }

    #[test]
    fn head_is_kept_and_bad_values_are_not_taken() {
        let h = Head { off: [42.5, -3.0], tool: Some(1), spindle: Some(0) };
        assert_eq!(Head::parse(Some(&h.stored())), h);
        assert_eq!(Head::parse(Some("{\"x\":9000,\"y\":\"5\",\"tool\":-1}")), Head::default());
        assert_eq!(Head::parse(None), Head::default());
        assert_eq!(Head::parse(Some("rubbish")), Head::default());
    }

    /// Marke bei Maschine 100/50 mit dem Fräser. Der Punkt sitzt 40 rechts davon: er trifft die Marke, wenn die Maschine
    /// bei 60/50 steht
    #[test]
    fn offset_from_two_positions_over_one_mark() {
        assert_eq!(Head::measured([100.0, 50.0], [60.0, 50.0]), Some([40.0, 0.0]));
        assert_eq!(Head::measured([-100.0, -50.0], [-97.5, -62.25]), Some([-2.5, 12.25]));
        assert_eq!(Head::measured([0.0, 0.0], [900.0, 0.0]), None);
        assert_eq!(Head::measured([f64::NAN, 0.0], [0.0, 0.0]), None);
    }

    #[test]
    fn switching_turns_the_spindle_off_first() {
        let off = vec!["M9".to_string(), "M5".to_string()];
        let h = Head { off: [0.0; 2], tool: Some(1), spindle: Some(0) };
        assert_eq!(switch_lines(true, false, &h, &off).unwrap(), ["M9", "M5", "$32=1"]);
        assert_eq!(switch_lines(false, false, &h, &off).unwrap(), ["M9", "M5", "$32=0"]);
        assert_eq!(switch_lines(true, true, &h, &off[1..]).unwrap(), ["M5", "M61 Q1"]);
        assert_eq!(switch_lines(false, true, &h, &off[1..]).unwrap(), ["M5", "M61 Q0"]);
        // ohne Nummer wird nicht geraten, gleiche Nummern schalten nichts um
        assert_eq!(switch_lines(true, true, &Head::default(), &off), Err("lst.needNumber"));
        assert_eq!(switch_lines(true, true, &Head { tool: Some(0), ..h }, &off), Err("lst.sameNumber"));
    }

    #[test]
    fn step_two_starts_only_with_a_known_laser_mode_and_the_same_maximum() {
        let no = |kv: &[(&str, &str)], max| refused(&set_of(kv), max).map(|r| r.0);
        assert_eq!(no(&[("$32", "1"), ("$30", "1000")], 1000.0), None);
        assert_eq!(no(&[("$32", "1"), ("$30", "1000.000")], 1000.0), None);
        assert_eq!(no(&[("$32", "0"), ("$30", "1000")], 1000.0), Some("lst.no.mode"));
        // unbekannt heißt nein
        assert_eq!(no(&[], 1000.0), Some("lst.no.unknown"));
        assert_eq!(no(&[("$32", "x")], 1000.0), Some("lst.no.unknown"));
        assert_eq!(no(&[("$32", "1")], 1000.0), Some("lst.no.max"));
        // $30 der Spindel: 100 % wären dort 24000
        assert_eq!(no(&[("$32", "1"), ("$30", "24000")], 1000.0), Some("lst.no.max"));
        // im Fräs-Modus gehört $30 zur Spindel und zählt nicht
        assert_eq!(board_max(&set_of(&[("$32", "0"), ("$30", "24000")])), None);
        assert_eq!(board_max(&set_of(&[("$32", "1"), ("$30", "24000")])), Some(24000.0));
    }

    const G: &str = "G21\nG90 (Kopf X9)\nM4 S0\nG0 X10 Y20 S0\nG1 X12.5 Y20 S300\n\n(own)\nG0 X0 Y200\n(end)\nG91\nG0 Z-0.5 S0\nG90\nG1 Y1.25\nS0\nM5 (off)\nG0 X50 Y60 S0\nG0 X0 Y0 S0 (park)\nM30";

    /// von Hand gerechnet: Kopf 40 rechts und 2,5 hinter der Spindel
    #[test]
    fn program_moves_the_laser_to_the_drawn_place() {
        let out = shifted(G, [40.0, 2.5], "(own)", "(end)");
        let want = "(laser head X40 Y2.5)\nG21\nG90 (Kopf X9)\nM4 S0\nG0 X-30 Y17.5 S0\nG1 X-27.5 Y17.5 S300\n\n(own)\nG0 X0 Y200\n(end)\nG91\nG0 Z-0.5 S0\nG90\nG1 Y-1.25\nS0\nM5 (off)\nG0 X10 Y57.5 S0\nG0 X0 Y0 S0 (park)\nM30";
        assert_eq!(out, want);
        assert_eq!(note_of(&out), [40.0, 2.5]);
        // ohne Versatz Zeichen für Zeichen dasselbe
        assert_eq!(shifted(G, [0.0, 0.0], "(own)", "(end)"), G);
        assert_eq!(note_of(G), [0.0, 0.0]);
    }

    #[test]
    fn coolant_output_is_found() {
        for g in ["M8", "G1 X1M08", "m8 (air)"] {
            assert!(switches_m8(g), "{g}");
        }
        for g in ["M80", "(M8)", "G0 X8 ; M8", "M9"] {
            assert!(!switches_m8(g), "{g}");
        }
    }

    #[test]
    fn relative_moves_and_foreign_notes_stay() {
        let out = shifted("G91\nG1 X1 Y1\nG90\nG1 X1 ; X5 bleibt\nM5", [1.0, 0.0], "(own)", "(end)");
        assert_eq!(out, "(laser head X1 Y0)\nG91\nG1 X1 Y1\nG90\nG1 X0 ; X5 bleibt\nM5");
        assert_eq!(note_of("(laser head X9999 Y0)"), [0.0, 0.0]);
        assert_eq!(note_of("(laser head Xnan Y0)"), [0.0, 0.0]);
        assert_eq!(note_of("(laser head"), [0.0, 0.0]);
    }
}
