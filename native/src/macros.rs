//! MAKROS IM PROBESTÜCK – Rechnung und Ablauf ohne Fenster (das Fenster ist macrotab.rs).
//!
//! Wie die App: Liste, Prüfen, Einlesen und Sichern wie src/macros.ts (Zwilling: tests/fixtures/macro-twins.json aus
//! native/tests/macro-fixtures.ts), Rechnen in Zeilen mit src-ui/macrocalc.rs (unverändert eingebunden), der Ablauf wie
//! src-ui/macrun.rs, Makros nach Ereignissen wie src-ui/macroev.rs. Gewartet wird hier blockierend im eigenen Faden.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – nicht an einer echten Maschine ausprobiert:
//!  - Zeile für Zeile, jede wartet auf die Antwort; vor jeder Zeile: gestoppt (Stopp-Zähler von mach.rs), Verbindung weg,
//!    Job läuft, Alarm → nichts mehr senden. Ein gestopptes Makro bleibt gestoppt.
//!  - Während ein Makro läuft, hält Stopp an und setzt danach zurück (Flag `probing` in mach.rs, wie cancelMacro der App).
//!  - Nach einem Ereignis läuft ein Makro nur von selbst, wenn keine Zeile etwas bewegt oder einschaltet
//!    (macrocalc::harmless); sonst wird jedes Mal gefragt. Befehle des Computers gibt es bei Ereignissen nie.
use crate::jobtext::js_string;
use crate::macrocalc::{self, CalcErr, Step, Vars};
use crate::probeio::Pio;
use serde_json::{json, Value};
use std::cell::Cell;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const MACRO_MAX: usize = 50;
pub const MACRO_NAME_MAX: usize = 40;
pub const MACRO_GCODE_MAX: usize = 4000;
/// GRBL nimmt höchstens 80 Zeichen pro Zeile
pub const MACRO_LINE_MAX: usize = 70;
pub const MACRO_FORMAT: &str = "cnc-craft-macros";
/// Speicher-Schlüssel wie in der App
pub const KEY: &str = "cnc_craft_macros";
pub const KEY_EV: &str = "cnc_craft_macro_events";
/// $H und lange Fahrten antworten spät (macrun.rs)
pub const LINE_TIMEOUT: f64 = 120000.0;
/// so lange wartet ein Ereignis auf Stillstand (macroev.rs)
pub const EV_WAIT_MS: u128 = 60000;
/// (Name in der Einstellung, Text)
pub const EVENTS: [(&str, &str); 3] = [("connect", "macro.ev.connect"), ("homed", "macro.ev.homed"), ("done", "macro.ev.done")];

#[derive(Clone, Debug, PartialEq)]
pub struct Macro {
    pub id: String,
    pub name: String,
    pub gcode: String,
    /// schon einmal zum Ausführen bestätigt (gilt nur für genau diesen Inhalt)
    pub confirmed: bool,
    /// Symbol auf dem Knopf (nur Namen aus MACRO_ICONS, leer = keins)
    pub icon: String,
}

/// Symbole, die ein Makro tragen darf (Namen aus src-wasm/icons.rs)
pub const MACRO_ICONS: [&str; 28] = [
    "home", "play", "target", "compass", "pin", "arrowUp", "arrowDown", "refresh", "laser", "flame", "endmill", "wrench", "screw", "magnet",
    "drop", "wind", "bolt", "plug", "bulb", "thermo", "camera", "check", "warning", "lock", "bell", "door", "star", "sparkle",
];

/// gespeichertes Symbol nur, wenn es in der Liste steht
fn clean_icon(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).filter(|s| MACRO_ICONS.contains(s)).unwrap_or("").to_string()
}

impl Macro {
    pub fn to_json(&self) -> Value {
        let mut j = json!({ "id": self.id, "name": self.name, "gcode": self.gcode, "confirmed": self.confirmed });
        if !self.icon.is_empty() {
            j["icon"] = json!(self.icon);
        }
        j
    }
}

// ---------------------------------------------------------------- wie JavaScript

/// `\s` in JavaScript
fn js_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}
/// `s.trim()`
fn js_trim(s: &str) -> &str {
    s.trim_matches(js_ws)
}
/// `s.length` (UTF-16)
fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}
/// `s.slice(0, n)` (UTF-16; ein halbes Zeichenpaar fällt weg)
fn js_slice(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut k = 0;
    for c in s.chars() {
        k += c.len_utf16();
        if k > n {
            break;
        }
        out.push(c);
    }
    out
}

/// `.replace(/\([^)]*\)/g, " ")`
fn drop_comments(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('(') {
        match rest[i..].find(')') {
            Some(j) => {
                out.push_str(&rest[..i]);
                out.push(' ');
                rest = &rest[i + j + 1..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}
/// `.replace(/;.*$/, "")` – „.“ trifft keinen Zeilenumbruch, „$“ nur das Ende
fn drop_semicolon(s: &str) -> String {
    for (i, _) in s.match_indices(';') {
        if !s[i..].chars().any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')) {
            return s[..i].to_string();
        }
    }
    s.to_string()
}
/// `.replace(/\s+/g, " ")`
fn squeeze(s: &str) -> String {
    let mut out = String::new();
    let mut ws = false;
    for c in s.chars() {
        if js_ws(c) {
            if !ws {
                out.push(' ');
            }
            ws = true;
        } else {
            out.push(c);
            ws = false;
        }
    }
    out
}

// ---------------------------------------------------------------- src/macros.ts

/// Zu sendende Zeilen: ohne Kommentare und Leerzeilen; $- und [-Zeilen bleiben (Werte können ; oder ( enthalten)
pub fn macro_lines(gcode: &str) -> Vec<String> {
    let mut parts: Vec<&str> = gcode.split('\n').collect();
    for p in parts.iter_mut() {
        *p = p.strip_suffix('\r').unwrap_or(p);
    }
    parts
        .into_iter()
        .map(|l| {
            let s = js_trim(l);
            if s.starts_with('$') || s.starts_with('[') {
                s.to_string()
            } else {
                js_trim(&squeeze(&drop_semicolon(&drop_comments(s)))).to_string()
            }
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// Lässt sich der G-Code so verschicken? ("" / empty / chars / long / size) und die Zeile
pub fn macro_problem(gcode: &str) -> (&'static str, String) {
    if js_len(gcode) > MACRO_GCODE_MAX {
        return ("size", String::new());
    }
    let lines = macro_lines(gcode);
    if lines.is_empty() {
        return ("empty", String::new());
    }
    for l in lines {
        if l.chars().any(|c| matches!(c, '?' | '!' | '~') || (c as u32) <= 0x1f || (c as u32) >= 0x7f) {
            return ("chars", l);
        }
        if js_len(&l) > MACRO_LINE_MAX {
            return ("long", l);
        }
    }
    ("", String::new())
}

/// Warum darf gerade kein Makro laufen? ("" = darf)
pub fn macro_block(connected: bool, state: &str, job_active: bool, busy: bool) -> &'static str {
    if !connected {
        return "noConn";
    }
    if job_active {
        return "job";
    }
    if state == "Alarm" {
        return "alarm";
    }
    if busy {
        return "busy";
    }
    if !state.is_empty() && state != "Idle" {
        return "state";
    }
    ""
}

fn clean_name(v: Option<&Value>) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js_string(x),
    };
    let s: String = s.chars().map(|c| if (c as u32) <= 0x1f || c == '\u{7f}' { ' ' } else { c }).collect();
    js_slice(js_trim(&s), MACRO_NAME_MAX)
}

fn id_ok(s: &str) -> bool {
    let n = s.chars().count();
    (1..=40).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Gespeicherte oder eingelesene Daten prüfen. `from_file`: nichts gilt als bestätigt, neue Kennungen
pub fn sanitize(raw: &Value, from_file: bool, new_id: &mut dyn FnMut() -> String) -> Vec<Macro> {
    let empty = vec![];
    let list = raw.as_array().unwrap_or(&empty);
    let mut out: Vec<Macro> = vec![];
    let mut seen = std::collections::HashSet::new();
    for r in list {
        if out.len() >= MACRO_MAX {
            break;
        }
        let Some(o) = r.as_object() else { continue };
        let name = clean_name(o.get("name"));
        let gcode = match o.get("gcode") {
            Some(Value::String(g)) => js_slice(&g.replace("\r\n", "\n"), MACRO_GCODE_MAX),
            _ => String::new(),
        };
        if name.is_empty() || js_trim(&gcode).is_empty() {
            continue;
        }
        let mut id = match o.get("id") {
            Some(Value::String(i)) if !from_file && id_ok(i) => i.clone(),
            _ => String::new(),
        };
        if id.is_empty() || seen.contains(&id) {
            id = new_id();
        }
        seen.insert(id.clone());
        let confirmed = !from_file && o.get("confirmed") == Some(&Value::Bool(true));
        out.push(Macro { id, name, gcode, confirmed, icon: clean_icon(o.get("icon")) });
    }
    out
}

/// Datei zum Sichern (JSON.stringify(…, null, 2))
pub fn build_file(list: &[Macro], app: &str) -> String {
    let macros: Vec<Value> = list
        .iter()
        .map(|m| {
            let mut j = json!({ "name": m.name, "gcode": m.gcode });
            if !m.icon.is_empty() {
                j["icon"] = json!(m.icon);
            }
            j
        })
        .collect();
    serde_json::to_string_pretty(&json!({ "format": MACRO_FORMAT, "version": 1, "app": app, "macros": macros })).unwrap_or_default()
}

/// Datei lesen; Err("invalid"), wenn es keine Makro-Datei ist
pub fn parse_file(text: &str, new_id: &mut dyn FnMut() -> String) -> Result<Vec<Macro>, &'static str> {
    let j: Value = serde_json::from_str(text).map_err(|_| "invalid")?;
    if j.get("format").and_then(Value::as_str) != Some(MACRO_FORMAT) || !j.get("macros").is_some_and(Value::is_array) {
        return Err("invalid");
    }
    Ok(sanitize(&j["macros"], true, new_id))
}

/// Rechnung, die sich nicht lesen lässt (calc_error in macroh.rs): die Zeile
pub fn calc_problem(gcode: &str) -> Option<String> {
    macro_lines(gcode).into_iter().find(|l| macrocalc::check(l).is_err())
}

/// Darf das Makro nach einem Ereignis ohne Frage laufen? (nur Zeilen, die nichts bewegen und nichts einschalten)
pub fn harmless(gcode: &str) -> bool {
    macro_lines(gcode).iter().all(|l| macrocalc::harmless(l))
}

/// neue Kennung (die App würfelt; hier Zeit und Zähler)
pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("m{:x}{:x}", t, N.fetch_add(1, Ordering::SeqCst))
}

// ---------------------------------------------------------------- Ablauf (src-ui/macrun.rs)

/// Ergebnis eines Laufs
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ran {
    Done,
    /// angehalten (Fehler, Alarm, Verbindung, Job) – Meldung steht schon da
    Stopped,
    /// abgebrochen mit Stopp
    Cancelled,
}

fn calc_why(io: &Pio, e: &CalcErr) -> String {
    match e {
        CalcErr::Syntax => io.tx.t("macro.calc.syntax"),
        CalcErr::Unknown(n) => io.tx.tv("macro.calc.unknown", &[("v", n.clone())]),
        CalcErr::Math => io.tx.t("macro.calc.math"),
        CalcErr::Long => io.tx.t("macro.calc.long"),
    }
}

/// Verbindung da, kein Job, kein Alarm (may_go; „andere Maschine“ deckt der Stopp-Zähler: Trennen zählt)
fn may_go(io: &Pio) -> bool {
    io.connected() && !io.m.has_job() && io.state() != "Alarm"
}

/// gemerkter Wert oder Position
fn look(io: &Pio, vars: &Mutex<Vars>, name: &str) -> Option<f64> {
    if let Some((machine, i)) = macrocalc::position(name) {
        let s = io.snap();
        let v = if i < 3 {
            Some(if machine { s.mpos[i] } else { s.wpos[i] })
        } else if machine {
            s.ext_mpos.get(i - 3).copied()
        } else {
            s.ext_wpos.get(i - 3).copied()
        };
        return v.filter(|v| v.is_finite());
    }
    vars.lock().ok()?.get(name).copied()
}

/// eine Zeile senden und auf die Antwort warten (noteManualLine + sendAndWait)
fn send(io: &Pio, line: &str) -> bool {
    io.w.note_manual_line(line);
    io.send_and_wait(line, LINE_TIMEOUT, false).ok
}

/// Warten, bis die Maschine steht und ihre Lage neu gemeldet hat (still in macrun.rs). false = gestoppt, gesperrt, zu lange
fn still(io: &Pio) -> bool {
    if io.stopped() || !may_go(io) {
        return false;
    }
    // G4 wird erst bestätigt, wenn alles davor gefahren ist
    if !send(io, "G4 P0") {
        return false;
    }
    let before = io.snap().reports;
    let t0 = Instant::now();
    while (t0.elapsed().as_millis() as f64) < LINE_TIMEOUT {
        if io.stopped() || !may_go(io) {
            return false;
        }
        let s = io.snap();
        if s.reports != before && s.state == "Idle" {
            return true;
        }
        io.sleep(40.0);
    }
    false
}

enum Calc {
    Send(String),
    Done,
    Stop,
}

fn calc(io: &Pio, vars: &Mutex<Vars>, line: &str) -> Calc {
    let bad = |e: &CalcErr| {
        io.log(io.tx.tv("macro.calcErr", &[("line", line.to_string()), ("why", calc_why(io, e))]));
        Calc::Stop
    };
    let step = match macrocalc::step(line) {
        Ok(s) => s,
        Err(e) => return bad(&e),
    };
    if (step == Step::Wait || macrocalc::reads_position(line)) && !still(io) {
        return Calc::Stop;
    }
    match step {
        Step::Plain => Calc::Send(line.to_string()),
        Step::Wait => Calc::Done,
        Step::Set(list) => {
            for (name, e) in list {
                match macrocalc::eval(&e, &|n| look(io, vars, n)) {
                    Ok(v) => {
                        if let Ok(mut m) = vars.lock() {
                            m.insert(name, v);
                        }
                    }
                    Err(x) => return bad(&x),
                }
            }
            Calc::Done
        }
        Step::Fill => match macrocalc::fill(line, &|n| look(io, vars, n)) {
            Ok(l) => Calc::Send(l),
            Err(x) => bad(&x),
        },
    }
}

/// Ein Makro ausführen (macro_run + run in macrun.rs): Zeile für Zeile, beim ersten Fehler ist Schluss
pub fn run(io: &Pio, name: &str, lines: &[String], vars: &Mutex<Vars>) -> Ran {
    let total = lines.len();
    io.log(io.tx.tv("macro.start", &[("name", name.to_string()), ("n", total.to_string())]));
    let mut done = 0usize;
    // was das Makro selbst eingeschaltet hat: endet es mit einem Fehler, bleibt das nicht ohne Aufsicht an
    let (tool, cool) = (Cell::new(false), Cell::new(false));
    let stopped = |done: usize| {
        if io.stopped() {
            return Ran::Cancelled;
        }
        // M9 zuerst: am Kühlmittel-Ausgang kann ein Umrichter hängen
        for (on, l) in [(cool.get(), "M9"), (tool.get(), "M5")] {
            if on && io.connected() && !io.m.has_job() {
                send(io, l);
            }
        }
        io.log(io.tx.tv("macro.stopped", &[("n", done.to_string()), ("total", total.to_string())]));
        Ran::Stopped
    };
    for line in lines {
        let plain = macrocalc::step(line) == Ok(Step::Plain);
        let out = if plain {
            line.clone()
        } else {
            match calc(io, vars, line) {
                Calc::Send(l) => l,
                Calc::Done => {
                    done += 1;
                    continue;
                }
                Calc::Stop => return stopped(done),
            }
        };
        // vor jeder Zeile (auch nach dem Warten): gestoppt, Verbindung, Job, Alarm
        if io.stopped() {
            return Ran::Cancelled;
        }
        if !may_go(io) {
            return stopped(done);
        }
        // vor dem Senden gemerkt: kommt keine Antwort, kann die Zeile trotzdem gewirkt haben
        if let Some(on) = crate::mach::tool_switch(&out) {
            tool.set(on);
        }
        if let Some(on) = crate::mach::coolant_switch(&out) {
            cool.set(on);
        }
        if !send(io, &out) {
            return stopped(done);
        }
        if io.stopped() {
            return Ran::Cancelled;
        }
        done += 1;
    }
    io.log(io.tx.tv("macro.done", &[("name", name.to_string())]));
    Ran::Done
}

// ---------------------------------------------------------------- Ereignisse (src-ui/macroev.rs)

/// Was sich seit dem letzten Bild geändert hat → welches Ereignis (0 Verbinden, 1 Referenzfahrt fertig, 2 Job fertig)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EvSeen {
    pub connected: bool,
    pub homed: bool,
    pub finished: u64,
}

/// Neue Ereignisse aus dem alten und dem neuen Stand (in dieser Reihenfolge)
pub fn events_between(old: &EvSeen, new: &EvSeen) -> Vec<usize> {
    let mut out = vec![];
    if new.connected && !old.connected {
        out.push(0);
    }
    // nur „lief gerade“ → „fertig“ derselben Verbindung (homeState pending → homed)
    if new.connected && old.connected && new.homed && !old.homed {
        out.push(1);
    }
    if new.connected && old.connected && new.finished > old.finished {
        out.push(2);
    }
    out
}

/// gewählte Makros je Ereignis ({"connect": id, …})
pub fn chosen(raw: Option<&Value>, ev: &str) -> String {
    raw.and_then(|v| v.get(ev)).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Wartet ein Ereignis noch (oder ist es vorbei)? Stand: Zeit seit dem Ereignis, Stillstand, gesperrt, Dialog offen
pub fn event_ready(waited: Duration, state: &str, blocked: bool, dialog: bool) -> Option<bool> {
    if waited.as_millis() > EV_WAIT_MS {
        return None;
    }
    Some(state == "Idle" && !blocked && !dialog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::texts::Texts;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex as M};

    fn counter() -> impl FnMut() -> String {
        let mut n = 0;
        move || {
            n += 1;
            format!("n{n}")
        }
    }

    /// Fälle aus native/tests/macro-fixtures.ts (src/macros.ts der App)
    #[test]
    fn twins_of_macros_ts() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/macro-twins.json")).expect("macro-twins.json – node native/tests/macro-fixtures.ts");
        let f: Value = serde_json::from_str(&text).unwrap();
        let mut n = 0;
        for c in f["lines"].as_array().unwrap() {
            let got = macro_lines(c["gcode"].as_str().unwrap());
            assert_eq!(json!(got), c["lines"], "lines {}", c["gcode"]);
            let (p, l) = macro_problem(c["gcode"].as_str().unwrap());
            assert_eq!((json!(p), json!(l)), (c["problem"]["problem"].clone(), c["problem"]["line"].clone()), "problem {}", c["gcode"]);
            n += 1;
        }
        for c in f["block"].as_array().unwrap() {
            let i = &c["in"];
            let got = macro_block(i["connected"].as_bool().unwrap(), i["state"].as_str().unwrap(), i["jobActive"].as_bool().unwrap(), i["busy"].as_bool().unwrap());
            assert_eq!(json!(got), c["out"], "{i}");
            n += 1;
        }
        for c in f["sanitize"].as_array().unwrap() {
            let got: Vec<Value> = sanitize(&c["raw"], c["fromFile"].as_bool().unwrap(), &mut counter()).iter().map(Macro::to_json).collect();
            assert_eq!(json!(got), c["out"], "{}", c["raw"]);
            n += 1;
        }
        for c in f["files"].as_array().unwrap() {
            let list = sanitize(&c["list"], false, &mut counter());
            assert_eq!(build_file(&list, "CNC Craft"), c["file"].as_str().unwrap());
            n += 1;
        }
        for c in f["parse"].as_array().unwrap() {
            let got = match parse_file(c["text"].as_str().unwrap(), &mut counter()) {
                Ok(l) => json!(l.iter().map(Macro::to_json).collect::<Vec<_>>()),
                Err(e) => json!({ "error": e }),
            };
            assert_eq!(got, c["out"], "{}", c["text"]);
            n += 1;
        }
        assert!(n > 40, "{n}");
    }

    /// a macro icon survives saving, the file and reading back; unknown names are dropped
    #[test]
    fn macro_icon_is_kept_and_checked() {
        let raw = json!([{ "id": "a", "name": "Home", "gcode": "$H", "icon": "home" }, { "id": "b", "name": "X", "gcode": "G0 X1", "icon": "<script>" }]);
        let l = sanitize(&raw, false, &mut counter());
        assert_eq!((l[0].icon.as_str(), l[1].icon.as_str()), ("home", ""));
        assert_eq!(l[0].to_json()["icon"], "home");
        assert!(l[1].to_json().get("icon").is_none());
        let back = parse_file(&build_file(&l, "CNC Craft"), &mut counter()).unwrap();
        assert_eq!(back[0].icon, "home");
        assert!(MACRO_ICONS.iter().all(|n| crate::appicons::ICONS.iter().any(|(k, _)| k == n)), "unknown icon name");
    }

    #[test]
    fn events_and_harmless() {
        let off = EvSeen::default();
        let on = EvSeen { connected: true, homed: false, finished: 0 };
        assert_eq!(events_between(&off, &on), vec![0]);
        assert_eq!(events_between(&on, &EvSeen { homed: true, ..on.clone() }), vec![1]);
        assert_eq!(events_between(&on, &EvSeen { finished: 1, ..on.clone() }), vec![2]);
        // nach dem Trennen nichts
        assert_eq!(events_between(&on, &off), Vec::<usize>::new());
        assert!(harmless("G54\n(park)\nM9\n%x = posx"));
        assert!(!harmless("G54\nG0 X10"));
        assert!(!harmless("M3 S1000"));
        assert_eq!(event_ready(Duration::from_secs(61), "Idle", false, false), None);
        assert_eq!(event_ready(Duration::from_secs(1), "Run", false, false), Some(false));
        assert_eq!(event_ready(Duration::from_secs(1), "Idle", false, false), Some(true));
        assert_eq!(chosen(Some(&json!({"homed": "a1"})), "homed"), "a1");
    }

    fn setup() -> (Link, Board) {
        let (b, r, w) = Board::start([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], Box::new(|_| false));
        let mut l = Link::default();
        l.attach(r, w);
        let t0 = Instant::now();
        while l.watch.snap().reports == 0 && t0.elapsed() < Duration::from_secs(3) {
            let _ = l.handle().map(|m| m.realtime(b'?'));
            std::thread::sleep(Duration::from_millis(20));
        }
        (l, b)
    }

    fn pio(l: &Link) -> (Pio, Arc<M<Vec<String>>>) {
        let log = Arc::new(M::new(vec![]));
        let lg = log.clone();
        let io = Pio::new(l.handle().unwrap(), l.watch.clone(), l.stop_counter(), Texts::new("en"), Box::new(move |s| lg.lock().unwrap().push(s)));
        (io, log)
    }

    /// statt Statusabfrage der App: der Fake-Board antwortet nur auf „?“ – hier ein Takt wie machine.rs ihn hat
    fn ticker(l: &Link) -> Arc<std::sync::atomic::AtomicBool> {
        let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (o, m) = (on.clone(), l.handle().unwrap());
        std::thread::spawn(move || {
            while o.load(Ordering::SeqCst) {
                let _ = m.realtime(b'?');
                std::thread::sleep(Duration::from_millis(30));
            }
        });
        on
    }

    /// Gleiche Zeilen in gleicher Reihenfolge wie die App (src-ui/macrun.rs): macroLines (Zwilling oben), dann macrocalc
    #[test]
    fn macro_sends_what_the_app_sends() {
        let (l, b) = setup();
        let tick = ticker(&l);
        let (io, log) = pio(&l);
        let vars = Mutex::new(Vars::new());
        let g = "G21 G90 (mm)\nG0 X10 Y5 ; park\n%wait\n%x0 = posx, y0 = posy\nG0 X[x0 + 2] Y[y0 * 2]\n$G";
        let lines = macro_lines(g);
        assert_eq!(run(&io, "Park", &lines, &vars), Ran::Done);
        tick.store(false, Ordering::SeqCst);
        let sent: Vec<String> = b.lines().into_iter().filter(|x| !x.starts_with('<')).collect();
        // macrun.rs: still() (G4 P0) vor %wait und noch einmal vor einer Zeile, die die Lage liest
        assert_eq!(sent, ["G21 G90", "G0 X10 Y5", "G4 P0", "G4 P0", "G0 X12 Y10", "$G"]);
        assert_eq!(vars.lock().unwrap().get("x0"), Some(&10.0));
        let log = log.lock().unwrap();
        assert!(log[0].starts_with("Macro \"Park\": 6 lines"), "{log:?}");
        assert!(log.last().unwrap().contains("sent"), "{log:?}");
    }

    /// Stopp mitten im Makro: Halt, dann Reset, und danach geht keine Zeile mehr hinaus
    #[test]
    fn stop_in_the_middle_holds_resets_and_stays_stopped() {
        let (l, b) = setup();
        let tick = ticker(&l);
        b.sim.lock().unwrap().speed = 1.0;
        l.probing.store(true, Ordering::SeqCst);
        let (io, log) = pio(&l);
        let vars = Mutex::new(Vars::new());
        let lines = macro_lines("G0 X100\n%wait\nG0 Y100\nG0 Z5");
        let h = std::thread::spawn(move || run(&io, "Lang", &lines, &vars));
        // warten, bis die erste Fahrt läuft
        let t0 = Instant::now();
        while l.watch.snap().state != "Run" && t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        l.stop().unwrap();
        assert_eq!(h.join().unwrap(), Ran::Cancelled);
        std::thread::sleep(Duration::from_millis(700));
        tick.store(false, Ordering::SeqCst);
        let sent: Vec<String> = b.lines();
        let hold = sent.iter().position(|x| x == "<!>").expect("hold");
        let reset = sent.iter().position(|x| x == "<0x18>").expect("reset");
        assert!(hold < reset, "{sent:?}");
        let lines: Vec<&String> = sent.iter().filter(|x| !x.starts_with('<')).collect();
        assert_eq!(lines.first().map(|s| s.as_str()), Some("G0 X100"));
        assert!(!lines.iter().any(|x| x.as_str() == "G0 Y100" || x.as_str() == "G0 Z5"), "{sent:?}");
        assert!(!log.lock().unwrap().iter().any(|x| x.contains("sent.")));
    }

    /// Stopp gleich nach einer Fahrzeile von Hand, bevor ein Bericht „Run“ zeigt: Halt, dann Reset – früher ging nur der
    /// Jog-Abbruch hinaus, und der G0 fuhr weiter
    #[test]
    fn stop_right_after_a_rapid_holds_and_resets() {
        let (l, b) = setup();
        let tick = ticker(&l);
        b.sim.lock().unwrap().speed = 1.0;
        l.send("G0 X100").unwrap();
        let shown = l.watch.snap().state;
        l.stop().unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        tick.store(false, Ordering::SeqCst);
        let sent = b.lines();
        assert_eq!(shown, "Idle", "{sent:?}");
        let hold = sent.iter().position(|x| x == "<!>").expect("hold");
        let reset = sent.iter().position(|x| x == "<0x18>").expect("reset");
        assert!(hold < reset, "{sent:?}");
        // nach einem Nullpunkt-Befehl (fährt nicht) bleibt es beim Jog-Abbruch
        let (l, b) = setup();
        l.send("G10 L20 P0 X0 Y0").unwrap();
        l.stop().unwrap();
        std::thread::sleep(Duration::from_millis(700));
        let sent = b.lines();
        assert!(!sent.iter().any(|x| x == "<!>" || x == "<0x18>"), "{sent:?}");
    }

    /// Ein Makro, das nach „Spindel an“ an einem Fehler endet, schaltet wieder aus, was es eingeschaltet hat
    #[test]
    fn a_failed_macro_switches_off_what_it_switched_on() {
        let sent = |text: &str| {
            let (l, b) = setup();
            let tick = ticker(&l);
            b.sim.lock().unwrap().canned.push(("G99".into(), "error:20\r\n".into()));
            let (io, _) = pio(&l);
            let r = run(&io, "S", &macro_lines(text), &Mutex::new(Vars::new()));
            tick.store(false, Ordering::SeqCst);
            (r, b.lines().into_iter().filter(|x| !x.starts_with('<')).collect::<Vec<_>>())
        };
        assert_eq!(sent("M3 S1000\nM8\nG99\nG0 X5"), (Ran::Stopped, ["M3 S1000", "M8", "G99", "M9", "M5"].map(String::from).to_vec()));
        assert_eq!(sent("M3 S1000\nM5\nG99"), (Ran::Stopped, ["M3 S1000", "M5", "G99"].map(String::from).to_vec()));
        // läuft es durch, bleibt die Spindel an, wie es im Makro steht
        assert_eq!(sent("M3 S1000"), (Ran::Done, vec!["M3 S1000".to_string()]));
    }

    /// Fehler in einer Zeile: Schluss, Meldung „n von total“
    #[test]
    fn alarm_or_error_ends_the_macro() {
        let (l, b) = setup();
        let tick = ticker(&l);
        let (io, log) = pio(&l);
        let vars = Mutex::new(Vars::new());
        b.raise_alarm(1);
        std::thread::sleep(Duration::from_millis(150));
        let lines = macro_lines("G0 X1\nG0 X2");
        assert_eq!(run(&io, "A", &lines, &vars), Ran::Stopped);
        tick.store(false, Ordering::SeqCst);
        assert!(!b.lines().iter().any(|x| x.starts_with("G0")));
        assert!(log.lock().unwrap().iter().any(|x| x.contains("0 of 2")), "{:?}", log.lock().unwrap());
        // unbekannter Wert: Rechnung hält an, bevor etwas hinausgeht
        let (l, b) = setup();
        let tick = ticker(&l);
        let (io, log) = pio(&l);
        let lines = macro_lines("G0 X[zz + 1]");
        assert_eq!(run(&io, "B", &lines, &Mutex::new(Vars::new())), Ran::Stopped);
        tick.store(false, Ordering::SeqCst);
        assert!(!b.lines().iter().any(|x| x.starts_with("G0")));
        assert!(log.lock().unwrap().iter().any(|x| x.contains("zz")));
    }
}
