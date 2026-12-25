//! MARLIN – Creality, Anycubic, Prusa-artige Boards, MPCNC/LowRider (V1 Engineering) …
//!
//! Marlin ist 3D-Drucker-Firmware und spricht anders als GRBL:
//!   - jede Zeile wird mit "ok" bestätigt – es gibt KEINE Echtzeit-Bytes (?, !, ~, Ctrl-X)
//!     → wir senden „Ping-Pong“: immer eine Zeile, dann auf "ok" warten (wie OctoPrint)
//!   - Position kommt per M114 ("X:10.00 Y:5.00 Z:0.00 E:0.00 Count …")
//!   - lange Fahrten: "echo:busy: processing" (Lebenszeichen)
//!   - unbekannte Befehle: "echo:Unknown command: …" und danach trotzdem "ok"
//!   - Pause = einfach nichts mehr schicken (Laser: zusätzlich M5), Stopp = M410 (Schnellstopp) + M5
//!   - Job-Ende: M400 (wartet, bis alle Fahrten fertig sind)
//!
//! GRBL-Zeilen aus der Oberfläche werden übersetzt:
//!   $H → G28 · $X → M999 · $$ → M503 · $I → M115 · $J=G91 X1 F… → G91 / G0 X1 F… / G90
//!   G10 L20 P1 X0 Y0 → G92 X0 Y0 · G4 P2 (Sekunden) → G4 S2 · einzelnes "F600" → G1 F600
//!
//! Meldet dieselben Ereignisse wie die GRBL-Verbindung (machine-status, machine-line, machine-job-…).

use crate::grbl::{clean_line, comment_of, is_tool_change};
use crate::machine::{jstr, Emit};
use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Wie lange eine Zeile ohne Lebenszeichen auf "ok" warten darf
const ACK_TIMEOUT: Duration = Duration::from_secs(30);
/// Mehr unbestätigte Schnellstopps schickt wiederholtes Drücken nicht (Empfangspuffer von Marlin: 128 Zeichen)
const STOP_ACKS_MAX: u8 = 8;
/// Position während eines Jobs etwa so oft abfragen
const POS_EVERY_JOB: Duration = Duration::from_millis(1000);
const POS_EVERY_IDLE: Duration = Duration::from_millis(400);

// ---------------------------------------------------------------------
// Übersetzen (reine Funktionen, getestet)
// ---------------------------------------------------------------------

/// GRBL-Zeile der Oberfläche -> Marlin-Zeilen. Err = gibt es bei Marlin nicht
pub fn translate_manual(line: &str) -> Result<Vec<String>, String> {
    let Some(c) = clean_line(line) else { return Ok(vec![]) };
    let u = c.to_ascii_uppercase();
    let u = u.trim();
    match u {
        "$H" => return Ok(vec!["G28".into()]),
        "$X" => return Ok(vec!["M999".into()]),
        "$$" => return Ok(vec!["M503".into()]),
        "$I" => return Ok(vec!["M115".into()]),
        "?" => return Ok(vec!["M114".into()]),
        _ => {}
    }
    if let Some(rest) = u.strip_prefix("$J=") {
        // Joggen: Einheiten/relativ aus dem Befehl übernehmen, danach wieder absolut
        let mut rel = false;
        let mut out = Vec::new();
        let mut moves: Vec<String> = Vec::new();
        for tok in rest.split_whitespace() {
            match tok {
                "G91" => rel = true,
                "G90" => rel = false,
                "G20" | "G21" => out.push(tok.to_string()),
                _ => moves.push(tok.to_string()),
            }
        }
        if moves.is_empty() { return Ok(out); }
        out.push(if rel { "G91".into() } else { "G90".into() });
        out.push(format!("G0 {}", moves.join(" ")));
        if rel { out.push("G90".into()); }
        return Ok(out);
    }
    if u.starts_with('$') { return Err("marlin-unsupported".into()); }
    if u.starts_with("G10") && u.contains("L20") {
        // Werkstück-Nullpunkt setzen -> aktuelle Position umbenennen
        let axes: Vec<&str> = u.split_whitespace().filter(|t| t.starts_with('X') || t.starts_with('Y') || t.starts_with('Z')).collect();
        if axes.is_empty() { return Ok(vec![]); }
        return Ok(vec![format!("G92 {}", axes.join(" "))]);
    }
    Ok(job_lines(u, &mut 1))
}

/// Wörter einer bereinigten Zeile ("G0X10 Y5" -> G0 X10 Y5). None = kein reiner G-Code (Text, Sonderzeichen)
fn split_words(u: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for c in u.chars().filter(|c| !c.is_whitespace()) {
        if c.is_ascii_uppercase() { out.push(c.to_string()); }
        else if c.is_ascii_digit() || matches!(c, '.' | '-' | '+') { out.last_mut()?.push(c); }
        else { return None; }
    }
    if out.iter().any(|w| w[1..].parse::<f64>().is_err()) { return None; }
    Some(out)
}

/// Befehlswort ohne führende Nullen: "G01" -> "G1"
fn norm(w: &str) -> String {
    let n = w[1..].trim_start_matches('0');
    format!("{}{}", &w[..1], if n.is_empty() || n.starts_with('.') { format!("0{}", n) } else { n.to_string() })
}

/// Wie `job_line`, aber Marlin führt je Zeile nur EINEN Befehl aus (aus "G21 G90 G0 X1" würde nur G21): Zeilen mit
/// mehreren Befehlen werden aufgeteilt, in der Reihenfolge, in der GRBL sie ausführt (Einstellungen, Spindel/Laser,
/// Kühlung, Warten, Nullpunkt, Fahrt, Halt). Zeilen mit einem Befehl bleiben genau wie bei `job_line`.
pub fn job_lines(cleaned: &str, motion: &mut u8) -> Vec<String> {
    let u = cleaned.trim().to_ascii_uppercase();
    let one = |m: &mut u8| job_line(&u, m).into_iter().collect::<Vec<_>>();
    let Some(words) = split_words(&u) else { return one(motion) };
    let is_cmd = |w: &str| w.starts_with('G') || w.starts_with('M');
    // Einstellungen und Schalter ohne eigene Achsen: "G90 X5" ist eine Fahrt. Alles andere (M92 X80 …) behält seine Achsen
    let no_axes = |c: &str| matches!(c, "G17" | "G18" | "G19" | "G20" | "G21" | "G40" | "G49" | "G53" | "G54" | "G55" | "G56" | "G57" | "G58" | "G59"
        | "G61" | "G64" | "G80" | "G90" | "G91" | "G93" | "G94" | "M3" | "M4" | "M5" | "M7" | "M8" | "M9");
    let is_axis = |w: &str| matches!(w.as_bytes()[0], b'X' | b'Y' | b'Z' | b'A' | b'B' | b'C' | b'U' | b'V' | b'W' | b'E' | b'I' | b'J' | b'K' | b'R');
    let cmd_words: Vec<String> = words.iter().filter(|w| is_cmd(w)).map(|w| norm(w)).collect();
    let alone = match cmd_words.as_slice() {
        [] => true,
        [c] => !(no_axes(c) && words.iter().any(|w| is_axis(w))),
        _ => false,
    };
    if alone { return one(motion); }
    // dieselben Wörter wie in `job_line` weglassen – aber nur sie, nicht die ganze Zeile
    let dropped = |c: &str| matches!(c, "G17" | "G94" | "G54" | "G40" | "G49" | "G80" | "G61" | "G64" | "M30" | "M2" | "M6" | "M48");
    let is_motion = |c: &str| matches!(c, "G0" | "G1" | "G2" | "G3" | "G5") || c.starts_with("G38");
    let takes_axes = |c: &str| is_motion(c) || matches!(c, "G28" | "G30" | "G92" | "G10");
    let rank = |c: &str| match c {
        "M3" | "M4" | "M5" => 1,
        "M7" | "M8" | "M9" => 2,
        "G4" => 3,
        "G28" | "G30" | "G92" | "G10" => 4,
        "M0" | "M1" => 6,
        c if is_motion(c) => 5,
        _ => 0,
    };
    // G53 gilt nur zusammen mit der Fahrt in derselben Zeile – bleibt davor stehen
    let g53 = words.iter().any(|w| norm(w) == "G53");
    let mut cmds: Vec<(String, Vec<String>)> = Vec::new();
    let mut params: Vec<(usize, String)> = Vec::new(); // (Befehle davor, Wort)
    for w in &words {
        if w.starts_with('T') || w.starts_with('N') { continue; }
        if !is_cmd(w) { params.push((cmds.len(), w.clone())); continue; }
        let c = norm(w);
        if !dropped(&c) && c != "G53" { cmds.push((c, Vec::new())); }
    }
    let mut loose: Vec<String> = Vec::new(); // Achsen/Vorschub ohne eigenen Fahrbefehl
    for (at, w) in params {
        let c0 = w.chars().next().unwrap_or(' ');
        let near = |ok: &dyn Fn(&str) -> bool| cmds[..at].iter().rposition(|c| ok(&c.0)).or_else(|| cmds.iter().position(|c| ok(&c.0)));
        let to = match c0 {
            'S' => near(&|c| c == "M3" || c == "M4")
                .or_else(|| at.checked_sub(1).filter(|&i| rank(&cmds[i].0) == 0 && cmds[i].0.starts_with('M') || cmds[i].0 == "G4"))
                .or_else(|| near(&is_motion)),
            'P' => near(&|c| c == "G4").or_else(|| at.checked_sub(1)),
            'F' => near(&is_motion),
            _ if is_axis(&w) => near(&|c| !no_axes(c) && !matches!(c, "G4" | "M0" | "M1")),
            _ => at.checked_sub(1),
        };
        match to {
            Some(i) => cmds[i].1.push(w),
            None if matches!(c0, 'P') => {} // gehörte zu einem weggelassenen Befehl
            None => loose.push(w),
        }
    }
    // Widerspruch in einer Zeile ("G91 G0 Z5 G90", zwei Fahrten): GRBL lehnt sie ab – Reihenfolge lassen, wie sie dasteht
    let has = |c: &str| cmds.iter().any(|x| x.0 == c);
    let clash = (has("G90") && has("G91")) || (has("G20") && has("G21")) || cmds.iter().filter(|c| takes_axes(&c.0)).count() > 1;
    if !clash { cmds.sort_by_key(|c| rank(&c.0)); }
    let mut out: Vec<String> = Vec::new();
    for (c, p) in &cmds {
        let l = if p.is_empty() { c.clone() } else { format!("{} {}", c, p.join(" ")) };
        if let Some(l) = job_line(&l, motion) {
            out.push(if g53 && is_motion(c) { format!("G53 {}", l) } else { l });
        }
    }
    if loose.iter().any(|w| !w.starts_with('S')) || (!loose.is_empty() && !cmds.is_empty()) {
        let l = job_line(&loose.join(" "), motion).unwrap_or_default();
        let l = if g53 && l.contains(|c| matches!(c, 'X' | 'Y' | 'Z')) { format!("G53 {}", l) } else { l };
        // vor einem Halt (M0/M1), sonst ans Ende
        let at = out.iter().position(|x| x == "M0" || x == "M1").unwrap_or(out.len());
        if !l.is_empty() { out.insert(at, l); }
    }
    out
}

/// Eine (bereinigte) Job-Zeile für Marlin anpassen. None = weglassen.
/// `motion` merkt sich den letzten G0/G1/G2/G3 (Marlin kennt keine „modalen“ Zeilen ohne G).
pub fn job_line(cleaned: &str, motion: &mut u8) -> Option<String> {
    let u = cleaned.trim().to_ascii_uppercase();
    if u.is_empty() { return None; }
    let first = u.split_whitespace().next().unwrap_or("");
    // GRBL/CNC-Kopfzeilen, die Marlin meist nicht kennt oder die schaden (M30 = SD-Datei löschen!)
    if matches!(first, "G17" | "G94" | "G54" | "G40" | "G49" | "G80" | "G61" | "G64" | "M30" | "M2" | "M02" | "M6" | "M06" | "M48") { return None; }
    if first.starts_with('T') && first[1..].chars().all(|c| c.is_ascii_digit()) { return None; }
    if first.starts_with('$') { return None; }
    // Bewegungsart merken
    for tok in u.split_whitespace() {
        match tok {
            "G0" | "G00" => *motion = 0,
            "G1" | "G01" => *motion = 1,
            "G2" | "G02" => *motion = 2,
            "G3" | "G03" => *motion = 3,
            _ => {}
        }
    }
    // G4 P = Sekunden (GRBL) -> G4 S (Marlin: P wären Millisekunden)
    if first == "G4" || first == "G04" {
        let mut out = vec!["G4".to_string()];
        for tok in u.split_whitespace().skip(1) {
            if let Some(v) = tok.strip_prefix('P') { out.push(format!("S{}", v)); } else { out.push(tok.to_string()); }
        }
        return Some(out.join(" "));
    }
    // Zeile ohne G/M (z. B. "F600" oder "X10 Y5") -> letzte Bewegungsart davor
    let c0 = first.chars().next().unwrap_or(' ');
    if matches!(c0, 'X' | 'Y' | 'Z' | 'I' | 'J' | 'F' | 'S') {
        let only_fs = u.split_whitespace().all(|t| t.starts_with('F') || t.starts_with('S'));
        let g = if only_fs { 1 } else { *motion };
        return Some(format!("G{} {}", g, u));
    }
    Some(u)
}

/// "X:10.00 Y:5.00 Z:0.00 E:0.00 Count X:…" -> (x, y, z)
pub fn parse_position(line: &str) -> Option<[f64; 3]> {
    let part = line.split("Count").next().unwrap_or(line);
    if !part.contains("X:") || !part.contains("Y:") { return None; }
    let mut v = [f64::NAN; 3];
    for tok in part.split_whitespace() {
        let (k, val) = match tok.split_once(':') { Some(x) => x, None => continue };
        let Ok(n) = val.parse::<f64>() else { continue };
        match k { "X" => v[0] = n, "Y" => v[1] = n, "Z" => v[2] = n, _ => {} }
    }
    if v[0].is_nan() || v[1].is_nan() { return None; }
    if v[2].is_nan() { v[2] = 0.0; }
    Some(v)
}

/// Version aus "FIRMWARE_NAME:Marlin 2.1.2.1 (…)" oder "echo:Marlin 2.0.9"
pub fn parse_version(line: &str) -> Option<String> {
    let i = line.find("Marlin")?;
    let rest = &line[i + 6..];
    let v: String = rest.trim_start().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-' || *c == '_').collect();
    Some(v)
}

// ---------------------------------------------------------------------
// Verbindung
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    Manual(u64),
    Job(usize),
    /// Teil einer Job-Zeile, nach dem noch mehr aus derselben Zeile kommt (bestätigt die Zeile noch nicht)
    Part(usize),
    Internal,
}

struct Job {
    lines: Vec<String>,
    notes: Vec<String>,
    next: usize,
    rest: VecDeque<(String, Who)>, // übrige Befehle der angefangenen Zeile (job_lines)
    acked: usize,
    paused: bool,
    stopping: bool,
    tool_change: Option<String>,
    tc_announced: bool,
    tc_emit: bool,       // Werkzeugwechsel melden, sobald M400 fertig ist
    finishing: bool,     // M400 gesendet – warten aufs Ende
    errors: usize,
    last_spindle: Option<String>, // letztes M3/M4 (zum Wiederherstellen nach Pause)
    /// Einheit (G20/G21), G90/G91 und Vorschub, wie das Programm sie zuletzt gesetzt hat: Von Hand fahren ändert alle drei
    modal: [Option<String>; 3],
    /// seit dem Halt wurde von Hand etwas geschickt
    hand: bool,
}

struct Inner {
    queue: VecDeque<(String, Who)>, // wartet aufs Senden (Handbefehle haben Vorrang vor Job-Zeilen)
    inflight: Option<(Who, Instant)>,
    stop_acks: u8,                  // so viele "ok" gehören noch zu einem Schnellstopp (M410 + M5 gingen an der Reihe vorbei)
    last_alive: Instant,
    unknown: Option<String>,        // "Unknown command" vor dem nächsten "ok"
    job: Option<Job>,
    pos: [f64; 3],
    last_pos_req: Instant,
    welcomed: bool,
    halted: bool,
    next_id: u64,
    feed_ov: i32,
    last_progress: Instant,
    motion: u8,
}

struct Shared {
    writer: Mutex<Box<dyn Write + Send>>,
    inner: Mutex<Inner>,
    alive: AtomicBool,
    emit: Emit,
    laser: bool,
}

#[derive(Clone)]
pub struct Marlin {
    sh: Arc<Shared>,
}

impl Marlin {
    /// laser = Laser-Maschine (bei Pause/Stopp wird M5 geschickt)
    pub fn start(mut reader: Box<dyn Read + Send>, writer: Box<dyn Write + Send>, laser: bool, emit: Emit) -> Marlin {
        let now = Instant::now();
        let sh = Arc::new(Shared {
            writer: Mutex::new(writer),
            inner: Mutex::new(Inner {
                queue: VecDeque::new(), inflight: None, stop_acks: 0, last_alive: now, unknown: None, job: None,
                pos: [0.0; 3], last_pos_req: now, welcomed: false, halted: false, next_id: 1, feed_ov: 100,
                last_progress: now, motion: 0,
            }),
            alive: AtomicBool::new(true),
            emit,
            laser,
        });
        let m = Marlin { sh };

        // ---- Lese-Thread ----
        let m1 = m.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 1024];
            let mut acc: Vec<u8> = Vec::with_capacity(512);
            while m1.sh.alive.load(Ordering::SeqCst) {
                match reader.read(&mut buf) {
                    Ok(0) => thread::sleep(Duration::from_millis(5)),
                    Ok(n) => {
                        for &b in &buf[..n] {
                            if b == b'\n' {
                                let line = String::from_utf8_lossy(&acc).trim().to_string();
                                acc.clear();
                                if !line.is_empty() { m1.handle_line(&line); }
                            } else if b != b'\r' {
                                acc.push(b);
                                if acc.len() > 4096 { acc.clear(); }
                            }
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::TimedOut || e.kind() == ErrorKind::WouldBlock || e.kind() == ErrorKind::Interrupted => {}
                    Err(e) => {
                        if m1.sh.alive.swap(false, Ordering::SeqCst) {
                            (m1.sh.emit)("machine-disconnected", format!("{{\"reason\":{}}}", jstr(&e.to_string())));
                        }
                        break;
                    }
                }
            }
        });

        // ---- Takt-Thread ----
        let m2 = m.clone();
        thread::spawn(move || {
            let t0 = Instant::now();
            let mut asked_version = false;
            while m2.sh.alive.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(100));
                // Boards, die beim Verbinden nicht neu starten, melden sich nicht -> nachfragen
                if !asked_version && t0.elapsed() > Duration::from_millis(2500) {
                    asked_version = true;
                    if !m2.sh.inner.lock().unwrap().welcomed { m2.enqueue("M115".into(), Who::Internal, true); }
                }
                m2.tick();
            }
        });
        m
    }

    /// Läuft gerade ein Job? (für sicheres Trennen/Beenden)
    pub fn has_job(&self) -> bool {
        self.sh.inner.lock().map(|i| i.job.is_some()).unwrap_or(false)
    }

    pub fn is_alive(&self) -> bool { self.sh.alive.load(Ordering::SeqCst) }
    pub fn shutdown(&self) { self.sh.alive.store(false, Ordering::SeqCst); }

    fn emit(&self, name: &str, json: String) { (self.sh.emit)(name, json); }

    fn status_json(&self, inner: &Inner) -> String {
        let st = if inner.halted { "Alarm" } else {
            match inner.job.as_ref() {
                Some(j) if j.paused || j.tool_change.is_some() => if j.tc_announced { "Idle" } else { "Hold" },
                Some(_) => "Run",
                // Schnellstopp noch nicht bestätigt: die Maschine steht noch nicht sicher
                None if inner.stop_acks > 0 => "Run",
                // Handbefehl unterwegs (z. B. Joggen) = fährt; M114/M400 zählen nicht
                None => if matches!(inner.inflight, Some((Who::Manual(_), _))) || inner.queue.iter().any(|q| matches!(q.1, Who::Manual(_))) { "Run" } else { "Idle" },
            }
        };
        let p = inner.pos;
        let r = |v: f64| (v * 1000.0).round() / 1000.0;
        format!("{{\"state\":{},\"sub\":null,\"mpos\":[{},{},{}],\"wpos\":[{},{},{}],\"feed\":0,\"spindle\":0,\"ov\":[{},100,100],\"pins\":\"\"}}",
            jstr(st), r(p[0]), r(p[1]), r(p[2]), r(p[0]), r(p[1]), r(p[2]), inner.feed_ov)
    }

    // -----------------------------------------------------------------
    // Antworten
    // -----------------------------------------------------------------

    fn handle_line(&self, line: &str) {
        let lower = line.to_ascii_lowercase();
        if lower == "ok" || lower.starts_with("ok ") || lower.starts_with("ok:") || lower.starts_with("ok\t") {
            self.on_ok();
            return;
        }
        {
            let mut inner = self.sh.inner.lock().unwrap();
            inner.last_alive = Instant::now();
        }
        if lower.starts_with("echo:busy") || lower.starts_with("busy:") { return; }
        if let Some(p) = parse_position(line) {
            let json = {
                let mut inner = self.sh.inner.lock().unwrap();
                inner.pos = p;
                self.status_json(&inner)
            };
            self.emit("machine-status", json);
            return;
        }
        // Temperatur-Meldungen ("T:20.0 /0.0 B:…") nicht in die Konsole
        if lower.starts_with("t:") || lower.starts_with(" t:") || lower.starts_with("b:") { return; }
        if lower.contains("unknown command") {
            self.sh.inner.lock().unwrap().unknown = Some(line.to_string());
        }
        if line == "start" || lower.contains("firmware_name:marlin") || lower.starts_with("echo:marlin") || lower.starts_with("marlin") {
            let first = {
                let mut inner = self.sh.inner.lock().unwrap();
                let f = !inner.welcomed || line == "start";
                inner.welcomed = true;
                if line == "start" {
                    // Board hat neu gestartet: alles Offene ist verloren
                    inner.inflight = None;
                    inner.stop_acks = 0;
                    inner.queue.clear();
                    inner.halted = false;
                }
                f
            };
            if line == "start" { self.abort_job("reset"); }
            if first || parse_version(line).is_some() {
                let v = parse_version(line).unwrap_or_default();
                self.emit("machine-welcome", format!("{{\"firmware\":\"Marlin\",\"version\":{},\"raw\":{}}}", jstr(&v), jstr(line)));
            }
        }
        if lower.contains("printer halted") || lower.contains("kill() called") || lower.starts_with("error:printer stopped") {
            self.sh.inner.lock().unwrap().halted = true;
            self.emit("machine-alarm", "{\"code\":-1}".into());
            self.abort_job("alarm");
        }
        let kind = if lower.starts_with("echo:") || lower.starts_with("//") { "msg" } else { "text" };
        self.emit("machine-line", format!("{{\"kind\":\"{}\",\"text\":{}}}", kind, jstr(line)));
    }

    fn on_ok(&self) {
        let mut out: Vec<(String, String)> = Vec::new();
        {
            let mut inner = self.sh.inner.lock().unwrap();
            inner.last_alive = Instant::now();
            let unknown = inner.unknown.take();
            let who = inner.inflight.take().map(|w| w.0);
            // Antworten kommen der Reihe nach: erst die Zeile, die beim Stopp unterwegs war, dann M410 und M5
            if who.is_none() && inner.stop_acks > 0 {
                inner.stop_acks -= 1;
                if inner.stop_acks == 0 { out.push(("machine-status".into(), self.status_json(&inner))); }
            }
            match who {
                Some(Who::Manual(id)) => match unknown {
                    None => out.push(("machine-line".into(), format!("{{\"kind\":\"ok\",\"id\":{}}}", id))),
                    Some(_) => out.push(("machine-line".into(), format!("{{\"kind\":\"error\",\"code\":20,\"id\":{}}}", id))),
                },
                Some(w @ (Who::Job(idx) | Who::Part(idx))) => {
                    if let Some(j) = inner.job.as_mut() {
                        if w == Who::Job(idx) { j.acked = j.acked.max(idx + 1); }
                        if let Some(u) = unknown {
                            // Marlin kennt den Befehl nicht – nicht anhalten, nur melden
                            j.errors += 1;
                            out.push(("machine-line".into(), format!("{{\"kind\":\"text\",\"text\":{}}}", jstr(&format!("⚠ {} ({})", u, j.lines.get(idx).cloned().unwrap_or_default())))));
                        }
                    }
                }
                Some(Who::Internal) => {
                    if let Some(j) = inner.job.as_mut() {
                        if j.tc_emit {
                            j.tc_emit = false;
                            out.push(("machine-job-toolchange".into(), format!("{{\"note\":{},\"index\":{}}}", jstr(j.tool_change.as_deref().unwrap_or("")), j.next.saturating_sub(1))));
                        }
                    }
                    // M400 am Job-Ende fertig?
                    let done = match inner.job.as_ref() { Some(j) => j.finishing && inner.queue.iter().all(|q| q.1 != Who::Internal) , None => false };
                    if done {
                        let j = inner.job.take().unwrap();
                        out.push(("machine-job-done".into(), format!("{{\"aborted\":false,\"reason\":\"done\",\"acked\":{},\"sent\":{},\"total\":{},\"errors\":{}}}", j.lines.len(), j.lines.len(), j.lines.len(), j.errors)));
                        out.push(("machine-status".into(), self.status_json(&inner)));
                    }
                }
                None => {}
            }
        }
        for (n, j) in out { self.emit(&n, j); }
        self.pump();
    }

    // -----------------------------------------------------------------
    // Senden
    // -----------------------------------------------------------------

    fn write_line(&self, s: &str) -> bool {
        let mut data = s.as_bytes().to_vec();
        data.push(b'\n');
        match self.sh.writer.lock() {
            Ok(mut w) => w.write_all(&data).and_then(|_| w.flush()).is_ok(),
            Err(_) => false,
        }
    }

    fn enqueue(&self, line: String, who: Who, front: bool) {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if front { inner.queue.push_front((line, who)); } else { inner.queue.push_back((line, who)); }
        }
        self.pump();
    }

    /// Nächste Zeile senden, wenn keine mehr unterwegs ist
    fn pump(&self) {
        let mut write_fail = false;
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.inflight.is_some() || inner.stop_acks > 0 { return; }
            // 1) Warteschlange (Handbefehle, interne Befehle)
            let next: Option<(String, Who)> = if let Some(q) = inner.queue.pop_front() {
                Some(q)
            } else {
                // 2) Position ab und zu abfragen
                let every = if inner.job.is_some() { POS_EVERY_JOB } else { POS_EVERY_IDLE };
                let want_pos = inner.welcomed && !inner.halted && inner.last_pos_req.elapsed() >= every;
                let job_next = {
                    let Inner { job, motion, .. } = &mut *inner;
                    let mut pick: Option<(String, Who)> = None;
                    if let Some(j) = job.as_mut() {
                        if !(j.paused || j.stopping) && !j.rest.is_empty() {
                            pick = j.rest.pop_front();
                        } else if !(j.paused || j.stopping || j.tool_change.is_some() || j.finishing) {
                            while j.next < j.lines.len() {
                                let idx = j.next;
                                if is_tool_change(&j.lines[idx]) {
                                    j.tool_change = Some(j.notes[idx].clone());
                                    j.tc_announced = false;
                                    j.next += 1;
                                    break;
                                }
                                j.next += 1;
                                let mut parts = job_lines(&j.lines[idx], motion);
                                // Halt in derselben Zeile ("M5 M0"): erst den Rest fahren, dann wie ein eigenes M0
                                if parts.len() > 1 && parts.iter().any(|p| is_tool_change(p)) {
                                    parts.retain(|p| !is_tool_change(p));
                                    j.tool_change = Some(j.notes[idx].clone());
                                    j.tc_announced = false;
                                }
                                let n = parts.len();
                                j.rest = parts.into_iter().enumerate().map(|(i, l)| (l, if i + 1 == n { Who::Job(idx) } else { Who::Part(idx) })).collect();
                                pick = j.rest.pop_front();
                                if pick.is_some() || j.tool_change.is_some() { break; }
                                j.acked = j.acked.max(idx + 1);
                            }
                            if pick.is_none() && j.tool_change.is_none() && j.next >= j.lines.len() {
                                j.finishing = true;
                                pick = Some(("M400".into(), Who::Internal));
                            }
                        } else if j.tool_change.is_some() && !j.tc_announced && !j.paused {
                            // Werkzeugwechsel: erst warten, bis alles gefahren ist (M400), dann melden
                            j.tc_announced = true;
                            j.tc_emit = true;
                            pick = Some(("M400".into(), Who::Internal));
                        }
                        if let Some((l, _)) = &pick {
                            match l.split_whitespace().next().unwrap_or("") {
                                "M3" | "M4" | "M03" | "M04" => j.last_spindle = Some(l.clone()),
                                "M5" | "M05" => j.last_spindle = None,
                                _ => {}
                            }
                            for w in l.split_whitespace() {
                                match w {
                                    "G20" | "G21" => j.modal[0] = Some(w.into()),
                                    "G90" | "G91" => j.modal[1] = Some(w.into()),
                                    _ if w.starts_with('F') && w.len() > 1 => j.modal[2] = Some(format!("G1 {w}")),
                                    _ => {}
                                }
                            }
                        }
                    }
                    pick
                };
                if want_pos && job_next.as_ref().map(|p| p.1 != Who::Internal).unwrap_or(true) {
                    inner.last_pos_req = Instant::now();
                    if let Some(jn) = job_next { inner.queue.push_front(jn); }
                    Some(("M114".into(), Who::Internal))
                } else {
                    job_next
                }
            };
            if let Some((line, who)) = next {
                if self.write_line(&line) {
                    inner.inflight = Some((who, Instant::now()));
                    inner.last_alive = Instant::now();
                } else {
                    write_fail = true;
                }
            }
        }
        if write_fail {
            if self.sh.alive.swap(false, Ordering::SeqCst) {
                self.emit("machine-disconnected", "{\"reason\":\"write failed\"}".into());
            }
        }
    }

    fn tick(&self) {
        let mut lost: Option<Who> = None;
        let mut stop_lost = false;
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.inflight.is_none() && inner.stop_acks > 0 && inner.last_alive.elapsed() > ACK_TIMEOUT {
                inner.stop_acks = 0;
                inner.last_alive = Instant::now();
                stop_lost = true;
            }
            if let Some((who, _)) = inner.inflight {
                if inner.last_alive.elapsed() > ACK_TIMEOUT {
                    inner.inflight = None;
                    inner.last_alive = Instant::now();
                    lost = Some(who);
                }
            }
        }
        if stop_lost { self.emit("machine-line", "{\"kind\":\"text\",\"text\":\"⚠ M410 / M5: no answer\"}".into()); }
        match lost {
            Some(Who::Manual(id)) => self.emit("machine-line", format!("{{\"kind\":\"timeout\",\"id\":{}}}", id)),
            Some(Who::Job(idx) | Who::Part(idx)) => {
                if let Some(j) = self.sh.inner.lock().unwrap().job.as_mut() { j.paused = true; }
                // wie bei der Pause: der Laser bleibt nicht im Stand an
                if self.sh.laser { self.enqueue("M5".into(), Who::Internal, true); }
                self.emit("machine-job-error", format!("{{\"index\":{},\"code\":-3,\"line\":\"timeout\"}}", idx));
            }
            _ => {}
        }
        self.pump();
        self.progress(false);
    }

    fn progress(&self, force: bool) {
        let json = {
            let mut inner = self.sh.inner.lock().unwrap();
            if !force && inner.last_progress.elapsed() < Duration::from_millis(250) { return; }
            inner.last_progress = Instant::now();
            match inner.job.as_ref() {
                Some(j) => format!("{{\"sent\":{},\"acked\":{},\"total\":{},\"paused\":{},\"toolChange\":{},\"stopping\":{},\"buffer\":0}}",
                    j.next, j.acked.min(j.lines.len().saturating_sub(1)), j.lines.len(), j.paused || j.tc_announced, j.tool_change.is_some(), j.stopping),
                None => return,
            }
        };
        self.emit("machine-job-progress", json);
    }

    fn emit_status(&self) {
        let json = self.status_json(&self.sh.inner.lock().unwrap());
        self.emit("machine-status", json);
    }

    fn abort_job(&self, reason: &str) {
        let j = self.sh.inner.lock().unwrap().job.take();
        if let Some(j) = j {
            self.emit("machine-job-done", format!("{{\"aborted\":true,\"reason\":{},\"acked\":{},\"sent\":{},\"total\":{},\"errors\":{}}}",
                jstr(reason), j.acked, j.next, j.lines.len(), j.errors));
        }
    }

    // -----------------------------------------------------------------
    // Öffentliche Befehle (wie Machine)
    // -----------------------------------------------------------------

    pub fn send_line(&self, line: &str) -> Result<u64, String> { self.send_line_unless(line, &|| false) }

    /// Wie `send_line`, aber nur, solange `stopped` nein sagt – geprüft unter derselben Sperre, mit der auch ein Stopp
    /// die Warteschlange leert. Merkt der Aufrufer sich den Stopp VOR dem Schnellstopp, geht danach nichts mehr hinaus
    pub fn send_line_unless(&self, line: &str, stopped: &dyn Fn() -> bool) -> Result<u64, String> {
        let lines = translate_manual(line)?;
        if lines.is_empty() { return Ok(0); }
        let id = {
            let mut inner = self.sh.inner.lock().unwrap();
            if stopped() { return Err("stopped".into()); }
            if let Some(j) = inner.job.as_ref() { if !(j.paused || j.tc_announced) { return Err("job running".into()); } }
            if lines.iter().any(|l| l == "M999") { inner.halted = false; }
            if let Some(j) = inner.job.as_mut() { j.hand = true; }
            if inner.queue.len() > 50 { return Err("busy".into()); }
            let id = inner.next_id;
            inner.next_id += 1;
            let n = lines.len();
            for (i, l) in lines.into_iter().enumerate() {
                let who = if i + 1 == n { Who::Manual(id) } else { Who::Internal };
                inner.queue.push_back((l, who));
            }
            id
        };
        self.pump();
        Ok(id)
    }

    pub fn realtime(&self, byte: u8) -> Result<(), String> {
        match byte {
            b'!' => self.pause_job().or(Ok(())),
            b'~' => self.resume_job().or(Ok(())),
            0x18 => {
                if self.sh.inner.lock().unwrap().job.is_some() { self.stop_job() } else { self.quickstop(); Ok(()) }
            }
            0x85 => { self.quickstop(); Ok(()) } // Joggen abbrechen
            0x90..=0x94 => {
                let ov = {
                    let mut inner = self.sh.inner.lock().unwrap();
                    inner.feed_ov = match byte {
                        0x90 => 100,
                        0x91 => (inner.feed_ov + 10).min(200),
                        0x92 => (inner.feed_ov - 10).max(10),
                        0x93 => (inner.feed_ov + 1).min(200),
                        _ => (inner.feed_ov - 1).max(10),
                    };
                    inner.feed_ov
                };
                // Noch nicht gesendete M220 ersetzen – sonst landet bei schnellen Klicks
                // (vorne eingereiht) ein alter Wert zuletzt
                self.sh.inner.lock().unwrap().queue.retain(|q| !(matches!(q.1, Who::Internal) && q.0.starts_with("M220 ")));
                self.enqueue(format!("M220 S{}", ov), Who::Internal, true);
                Ok(())
            }
            _ => Ok(()), // Status kommt von selbst; Spindel/Eilgang-Overrides gibt es so nicht
        }
    }

    /// Schnellstopp: Warteschlange leeren, M410 (stoppt sofort, wenn Marlin den Notfall-Parser hat), Laser/Spindel aus.
    /// Beides geht SOFORT auf die Leitung, auch wenn die laufende Zeile noch nicht bestätigt ist: der Notfall-Parser liest
    /// M410 schon beim Empfang, und eine lange Fahrt ließe den Stopp sonst bis zu ihrem Ende warten. Es bleibt bei höchstens
    /// drei Zeilen im Board (Marlin hat Platz für vier); ihre "ok" zählt `stop_acks`, bis dahin geht nichts Neues hinaus
    fn quickstop(&self) {
        let mut write_fail = false;
        let dropped: Vec<u64> = {
            let mut inner = self.sh.inner.lock().unwrap();
            let ids = inner.queue.iter().filter_map(|q| if let Who::Manual(id) = q.1 { Some(id) } else { None }).collect();
            inner.queue.clear();
            if inner.stop_acks <= STOP_ACKS_MAX {
                if self.write_line("M410") && self.write_line("M5") {
                    inner.stop_acks += 2;
                    inner.last_alive = Instant::now();
                } else {
                    write_fail = true;
                }
            }
            ids
        };
        for id in dropped { self.emit("machine-line", format!("{{\"kind\":\"timeout\",\"id\":{}}}", id)); }
        if write_fail && self.sh.alive.swap(false, Ordering::SeqCst) {
            self.emit("machine-disconnected", "{\"reason\":\"write failed\"}".into());
        }
    }

    /// Ist ein Schnellstopp noch nicht bestätigt? (Trennen und Beenden warten darauf, siehe `stop_for_close`)
    pub fn stop_pending(&self) -> bool {
        self.is_alive() && self.sh.inner.lock().unwrap().stop_acks > 0
    }

    pub fn start_job(&self, raw_lines: Vec<String>) -> Result<usize, String> {
        let mut lines = Vec::new();
        let mut notes = Vec::new();
        for l in &raw_lines {
            if let Some(c) = clean_line(l) { notes.push(comment_of(l)); lines.push(c); }
        }
        if lines.is_empty() { return Err("empty".into()); }
        let n = lines.len();
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.job.is_some() { return Err("busy".into()); }
            if inner.halted { return Err("alarm".into()); }
            inner.motion = 0;
            inner.job = Some(Job { lines, notes, next: 0, rest: VecDeque::new(), acked: 0, paused: false, stopping: false, tool_change: None, tc_announced: false, tc_emit: false, finishing: false, errors: 0, last_spindle: None, modal: [None, None, None], hand: false });
        }
        self.pump();
        self.progress(true);
        Ok(n)
    }

    pub fn pause_job(&self) -> Result<(), String> {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            let j = inner.job.as_mut().ok_or("no job")?;
            j.paused = true;
        }
        // Laser: sobald die gepufferten Fahrten fertig sind, Laser aus
        if self.sh.laser { self.enqueue("M5".into(), Who::Internal, true); }
        self.progress(true);
        Ok(())
    }

    pub fn resume_job(&self) -> Result<(), String> {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            let j = inner.job.as_mut().ok_or("no job")?;
            // Wechsel vorgemerkt, aber noch nicht gemeldet (die Maschine fährt noch, M400 steht aus): er bleibt. Sonst
            // liefe der Job mit dem alten Werkzeug weiter (Issue #26)
            if j.tc_announced && !j.tc_emit {
                j.tool_change = None;
                j.tc_announced = false;
            }
            j.paused = false;
            // Von Hand gefahren (G21, G91, eigener Vorschub, G90): das Programm bekommt seine Einstellungen zurück
            let mut restore: Vec<String> = if std::mem::take(&mut j.hand) { j.modal.iter().flatten().cloned().collect() } else { Vec::new() };
            if self.sh.laser { restore.extend(j.last_spindle.clone()); }
            // HINTEN anstellen: Wartet das M5 der Pause noch auf seinen Platz (eine Zeile ist noch unterwegs), käme es sonst
            // erst nach dem Einschalten dran, und der Rest liefe ohne Laser. Job-Zeilen kommen erst nach der Warteschlange
            inner.queue.extend(restore.into_iter().map(|l| (l, Who::Internal)));
        }
        self.pump();
        self.progress(true);
        Ok(())
    }

    pub fn stop_job(&self) -> Result<(), String> {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.job.is_none() { return Err("no job".into()); }
            inner.queue.clear();
        }
        self.abort_job("stopped");
        self.quickstop();
        self.emit_status();
        Ok(())
    }
}

// =====================================================================
// TESTS mit einem simulierten Marlin-Board
// =====================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver, Sender as TxS};

    #[test]
    fn manual_translation() {
        assert_eq!(translate_manual("$H").unwrap(), vec!["G28"]);
        assert_eq!(translate_manual("$J=G21 G91 X10 F3000").unwrap(), vec!["G21", "G91", "G0 X10 F3000", "G90"]);
        assert_eq!(translate_manual("G10 L20 P1 X0 Y0").unwrap(), vec!["G92 X0 Y0"]);
        assert_eq!(translate_manual("G10 L20 P0 X0 Y0").unwrap(), vec!["G92 X0 Y0"]);
        assert_eq!(translate_manual("G10 L20 P0 Z1.500").unwrap(), vec!["G92 Z1.500"]);
        assert_eq!(translate_manual("$$").unwrap(), vec!["M503"]);
        assert!(translate_manual("$130=300").is_err());
        assert_eq!(translate_manual("G21 G90 G0 X0 Y0").unwrap(), vec!["G21", "G90", "G0 X0 Y0"]);
        assert_eq!(translate_manual("(nur Kommentar)").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn one_command_lines() {
        let mut m = 0u8;
        assert_eq!(job_line("G17", &mut m), None);
        assert_eq!(job_line("M30", &mut m), None);
        assert_eq!(job_line("T2", &mut m), None);
        assert_eq!(job_line("G4 P2", &mut m).unwrap(), "G4 S2");
        assert_eq!(job_line("F600", &mut m).unwrap(), "G1 F600");
        assert_eq!(job_line("G1 X1 Y1 F500", &mut m).unwrap(), "G1 X1 Y1 F500");
        assert_eq!(job_line("X2 Y2", &mut m).unwrap(), "G1 X2 Y2");
        assert_eq!(job_line("G0 X0", &mut m).unwrap(), "G0 X0");
        assert_eq!(job_line("Y5", &mut m).unwrap(), "G0 Y5");
    }

    /// Marlin führt je Zeile nur den ersten Befehl aus -> aufteilen, Reihenfolge wie bei GRBL
    #[test]
    fn several_commands_in_one_line() {
        let go = |l: &str| job_lines(l, &mut 0);
        assert_eq!(go("G21 G90"), vec!["G21", "G90"]);
        assert_eq!(go("G21 G90 G0 X1.00 Y2.00"), vec!["G21", "G90", "G0 X1.00 Y2.00"]);
        assert_eq!(go("g21g90g0x1y-2.5"), vec!["G21", "G90", "G0 X1 Y-2.5"]);
        // Weggelassen wird nur das Wort, nicht die ganze Zeile
        assert_eq!(go("G17 G21 G90 G94"), vec!["G21", "G90"]);
        assert_eq!(go("G54 G0 X5"), vec!["G0 X5"]);
        assert_eq!(go("G64 P0.01 G90"), vec!["G90"]);
        assert_eq!(go("M5 M30"), vec!["M5"]);
        assert!(go("M9 T2 M6").iter().all(|l| l == "M9"));
        // Spindel/Laser, Warten und Einstellungen vor der Fahrt; S gehört zu M3/M4, P zu G4
        assert_eq!(go("G1 X10 F600 M3 S500"), vec!["M3 S500", "G1 X10 F600"]);
        assert_eq!(go("G0 X0 Y0 M5"), vec!["M5", "G0 X0 Y0"]);
        assert_eq!(go("M3 S1000 G4 P2"), vec!["M3 S1000", "G4 S2"]);
        assert_eq!(go("G90 G1 X5 S300"), vec!["G90", "G1 X5 S300"]);
        assert_eq!(go("G21 G90 F800"), vec!["G21", "G90", "G1 F800"]);
        assert_eq!(go("G90 G92 X0 Y0"), vec!["G90", "G92 X0 Y0"]);
        // Fahrt ohne G: letzte Bewegungsart, und sie wird gemerkt
        let mut m = 1;
        assert_eq!(job_lines("G90 X5 Y6", &mut m), vec!["G90", "G1 X5 Y6"]);
        assert_eq!(job_lines("G90 G0 X1", &mut m), vec!["G90", "G0 X1"]);
        assert_eq!(job_lines("Y3", &mut m), vec!["G0 Y3"]);
        assert_eq!(go("G91 X5"), vec!["G91", "G0 X5"]);
        // Achsen anderer Befehle werden nie zu einer Fahrt
        assert_eq!(go("M92 X80 Y80"), vec!["M92 X80 Y80"]);
        assert_eq!(go("M92 X80 M500"), vec!["M92 X80", "M500"]);
        assert_eq!(go("G90 G28 X0"), vec!["G90", "G28 X0"]);
        // G53 gilt nur für seine Zeile: bleibt vor der Fahrt, nie einzeln
        assert_eq!(go("G53 G0 Z0"), vec!["G53 G0 Z0"]);
        assert_eq!(go("G90 G53 G0 Z-5"), vec!["G90", "G53 G0 Z-5"]);
        // widersprüchlich: Reihenfolge bleibt stehen (Rückkehr zu G90 erst nach der Fahrt)
        assert_eq!(go("G91 G0 Z5 G90"), vec!["G91", "G0 Z5", "G90"]);
        // ein Befehl oder Text: wie bisher
        for l in ["G1 X1 Y1 F500", "M3 S500", "X5", "F600", "G4 P2", "M117 G1 HALLO!"] {
            let (mut a, mut b) = (1, 1);
            assert_eq!(job_lines(l, &mut a), job_line(l, &mut b).into_iter().collect::<Vec<_>>(), "{l}");
            assert_eq!(a, b);
        }
    }

    /// Job mit mehreren Befehlen je Zeile: alles einzeln, Zeilenzahl bleibt die des Programms, M0 in der Zeile hält an
    #[test]
    fn job_with_several_commands_per_line() {
        let rec = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(rec.clone(), Arc::new(Mutex::new(0)));
        let (emit, ev) = collect();
        let m = Marlin::start(r, w, false, emit);
        wait_for(&ev, "machine-welcome", "", 2).unwrap();
        let job = ["G17 G21 G90", "M3 S1000 G4 P0", "G0 X1 Y1", "G1 X2 F100 M8", "M5 M0 (WERKZEUG 2)", "G90 G0 X3"];
        assert_eq!(m.start_job(job.iter().map(|s| s.to_string()).collect()).unwrap(), 6);
        assert!(wait_for(&ev, "machine-job-toolchange", "WERKZEUG 2", 3).is_some());
        let sent = || rec.lock().unwrap().iter().filter(|l| *l != "M114").cloned().collect::<Vec<_>>();
        let before = vec!["G21", "G90", "M3 S1000", "G4 S0", "G0 X1 Y1", "M8", "G1 X2 F100", "M5", "M400"];
        assert_eq!(sent(), before);
        m.resume_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", "\"aborted\":false", 3).expect("done");
        assert!(done.contains("\"acked\":6") && done.contains("\"errors\":1"), "{}", done); // M8 kennt das Schein-Board nicht
        assert_eq!(sent()[before.len()..], ["G90", "G0 X3", "M400"]);
        m.shutdown();
    }

    #[test]
    fn parsing() {
        assert_eq!(parse_position("X:10.00 Y:5.50 Z:0.20 E:0.00 Count X:800 Y:440 Z:80").unwrap(), [10.0, 5.5, 0.2]);
        assert!(parse_position("echo:busy: processing").is_none());
        assert_eq!(parse_version("FIRMWARE_NAME:Marlin 2.1.2.1 (Jun 1 2023) SOURCE_CODE_URL:…").unwrap(), "2.1.2.1");
        assert_eq!(parse_version("echo:Marlin bugfix-2.1.x").unwrap(), "bugfix-2.1.x");
    }

    struct FakeReader { rx: Receiver<u8> }
    impl Read for FakeReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.rx.recv_timeout(Duration::from_millis(20)) {
                Ok(b) => {
                    buf[0] = b;
                    let mut n = 1;
                    while n < buf.len() { match self.rx.try_recv() { Ok(b) => { buf[n] = b; n += 1; } Err(_) => break } }
                    Ok(n)
                }
                Err(_) => Err(std::io::Error::new(ErrorKind::TimedOut, "timeout")),
            }
        }
    }
    struct FakeWriter { tx: TxS<u8> }
    impl Write for FakeWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> { for &b in buf { let _ = self.tx.send(b); } Ok(buf.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    /// Simuliertes Marlin: höchstens 4 Befehle im Puffer (BUFSIZE), "ok" nach dem Abarbeiten
    fn spawn_board(received: Arc<Mutex<Vec<String>>>, max_queued: Arc<Mutex<usize>>) -> (Box<dyn Read + Send>, Box<dyn Write + Send>) {
        let (to_tx, to_rx) = channel::<u8>();
        let (from_tx, from_rx) = channel::<u8>();
        thread::spawn(move || {
            let send = |s: &str| for b in s.bytes() { let _ = from_tx.send(b); };
            send("start\necho:Marlin 2.1.2.1\necho: Last Updated: 2023-06-01\n");
            let mut line = Vec::new();
            let mut q: VecDeque<String> = VecDeque::new();
            let (mut x, mut y) = (0.0f64, 0.0f64);
            let mut ticks = 0u32;
            loop {
                match to_rx.recv_timeout(Duration::from_millis(2)) {
                    Ok(b'\n') => {
                        let l = String::from_utf8_lossy(&line).to_string();
                        line.clear();
                        received.lock().unwrap().push(l.clone());
                        q.push_back(l);
                        let mut m = max_queued.lock().unwrap();
                        if q.len() > *m { *m = q.len(); }
                    }
                    Ok(b) => line.push(b),
                    Err(_) => {}
                }
                ticks += 1;
                if ticks % 2 == 0 {
                    if let Some(l) = q.pop_front() {
                        let first = l.split_whitespace().next().unwrap_or("").to_string();
                        if first == "M114" { send(&format!("X:{:.2} Y:{:.2} Z:0.00 E:0.00 Count X:0 Y:0 Z:0\n", x, y)); }
                        if first == "M115" { send("FIRMWARE_NAME:Marlin 2.1.2.1 (Jun 1 2023) MACHINE_TYPE:Ender-3\n"); }
                        if first == "G0" || first == "G1" {
                            for t in l.split_whitespace() {
                                if let Some(v) = t.strip_prefix('X') { x = v.parse().unwrap_or(x); }
                                if let Some(v) = t.strip_prefix('Y') { y = v.parse().unwrap_or(y); }
                            }
                        }
                        let known = ["G0", "G1", "G2", "G3", "G4", "G21", "G90", "G91", "G92", "G28", "M3", "M4", "M5", "M114", "M115", "M400", "M410", "M220", "M503", "M999"];
                        if !known.contains(&first.as_str()) { send(&format!("echo:Unknown command: \"{}\"\n", l)); }
                        if first == "M400" {
                            send("echo:busy: processing\n");
                            thread::sleep(Duration::from_millis(250)); // die letzten Bahnen fahren noch
                        }
                        send("ok\n");
                    }
                }
            }
        });
        (Box::new(FakeReader { rx: from_rx }), Box::new(FakeWriter { tx: to_tx }))
    }

    fn collect() -> (Emit, Arc<Mutex<Vec<(String, String)>>>) {
        let ev: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let e2 = ev.clone();
        (Arc::new(move |n: &str, j: String| e2.lock().unwrap().push((n.to_string(), j))), ev)
    }

    fn wait_for(ev: &Arc<Mutex<Vec<(String, String)>>>, name: &str, needle: &str, secs: u64) -> Option<String> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            if let Some((_, j)) = ev.lock().unwrap().iter().find(|(n, j)| n == name && j.contains(needle)) { return Some(j.clone()); }
            thread::sleep(Duration::from_millis(10));
        }
        None
    }

    #[test]
    fn full_job_ping_pong() {
        let rec = Arc::new(Mutex::new(Vec::new()));
        let maxq = Arc::new(Mutex::new(0));
        let (r, w) = spawn_board(rec.clone(), maxq.clone());
        let (emit, ev) = collect();
        let m = Marlin::start(r, w, true, emit);
        assert!(wait_for(&ev, "machine-welcome", "2.1.2.1", 2).is_some());
        assert!(wait_for(&ev, "machine-status", "Idle", 3).is_some());
        let mut job = vec!["G21".to_string(), "G90".into(), "G17 (CNC-Kopf)".into(), "M4 S0".into(), "F1200".into()];
        for i in 0..60 { job.push(format!("G1 X{} Y{} S128", i, i)); }
        job.push("M8 (Luft)".into());
        job.push("M5".into());
        job.push("M30".into());
        let n = m.start_job(job).unwrap();
        assert_eq!(n, 68);
        let done = wait_for(&ev, "machine-job-done", "", 10).expect("done");
        assert!(done.contains("\"aborted\":false"), "{}", done);
        assert!(done.contains("\"errors\":1"), "{}", done); // M8 unbekannt -> nur Warnung
        let r = rec.lock().unwrap().clone();
        assert!(!r.iter().any(|l| l.starts_with("G17") || l.starts_with("M30")), "{:?}", r);
        assert!(r.iter().any(|l| l == "G1 F1200"));
        assert!(r.iter().any(|l| l == "M400"));
        assert!(r.iter().any(|l| l == "M114"), "Position wird zwischendurch abgefragt");
        assert!(*maxq.lock().unwrap() <= 1, "Ping-Pong: nie mehr als eine Zeile unterwegs");
        // Position kam an
        assert!(wait_for(&ev, "machine-status", "59", 2).is_some());
        m.shutdown();
    }

    #[test]
    fn tool_change() {
        let rec = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(rec.clone(), Arc::new(Mutex::new(0)));
        let (emit, ev) = collect();
        let m = Marlin::start(r, w, false, emit);
        wait_for(&ev, "machine-welcome", "", 2).unwrap();
        m.start_job(vec!["M3 S1000".into(), "G1 X1 F100".into(), "M0 (WERKZEUG 2)".into(), "G1 X2".into()]).unwrap();
        assert!(wait_for(&ev, "machine-job-toolchange", "WERKZEUG 2", 3).is_some());
        assert!(!rec.lock().unwrap().iter().any(|l| l == "M0"), "M0 geht nicht an Marlin");
        assert!(!rec.lock().unwrap().iter().any(|l| l == "G1 X2"));
        m.resume_job().unwrap();
        assert!(wait_for(&ev, "machine-job-done", "\"aborted\":false", 3).is_some());
        assert!(rec.lock().unwrap().iter().any(|l| l == "G1 X2"));
        m.shutdown();
    }

    /// Issue #26: Weiter, während die Maschine die letzten Bahnen vor dem Werkzeugwechsel noch fährt (M400 steht aus),
    /// überspringt den Wechsel nicht; in einer Pause beginnt er nicht von selbst
    #[test]
    fn resume_never_skips_a_tool_change() {
        let rec = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(rec.clone(), Arc::new(Mutex::new(0)));
        let (emit, ev) = collect();
        let m = Marlin::start(r, w, false, emit);
        wait_for(&ev, "machine-welcome", "", 2).unwrap();
        let sent = |l: &str| rec.lock().unwrap().iter().any(|x| x == l);
        let job = || vec!["G1 X1 F100".to_string(), "M0 (TOOL 2)".into(), "G1 X2".into()];
        m.start_job(job()).unwrap();
        let t0 = Instant::now();
        while !sent("M400") && t0.elapsed() < Duration::from_secs(3) { thread::sleep(Duration::from_millis(2)); }
        m.resume_job().unwrap();
        let tc = wait_for(&ev, "machine-job-toolchange", "TOOL 2", 3).expect("tool change");
        assert!(tc.contains("\"index\":1"), "{tc}");
        thread::sleep(Duration::from_millis(100));
        assert!(!sent("G1 X2"), "waits at the tool change");
        m.resume_job().unwrap();
        assert!(wait_for(&ev, "machine-job-done", "\"aborted\":false", 3).is_some());
        assert!(sent("G1 X2"));
        // Pause vor dem Wechsel: er wird erst nach „Weiter“ gemeldet
        ev.lock().unwrap().clear();
        m.start_job(job()).unwrap();
        m.pause_job().unwrap();
        assert!(wait_for(&ev, "machine-job-toolchange", "", 1).is_none(), "nothing starts while paused");
        m.resume_job().unwrap();
        assert!(wait_for(&ev, "machine-job-toolchange", "TOOL 2", 3).is_some());
        m.stop_job().unwrap();
        m.shutdown();
    }

    #[test]
    fn manual_and_pause_stop() {
        let rec = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(rec.clone(), Arc::new(Mutex::new(0)));
        let (emit, ev) = collect();
        let m = Marlin::start(r, w, true, emit);
        wait_for(&ev, "machine-welcome", "", 2).unwrap();
        let id = m.send_line("$J=G21 G91 X5 F1000").unwrap();
        assert!(wait_for(&ev, "machine-line", &format!("\"kind\":\"ok\",\"id\":{}", id), 3).is_some());
        let id2 = m.send_line("G99").unwrap();
        assert!(wait_for(&ev, "machine-line", &format!("\"kind\":\"error\",\"code\":20,\"id\":{}", id2), 3).is_some());
        // Pause mitten im Job: Laser aus, danach M4 wieder an
        let mut job = vec!["M4 S0".to_string()];
        for i in 0..400 { job.push(format!("G1 X{} S100", i)); }
        m.start_job(job).unwrap();
        thread::sleep(Duration::from_millis(150));
        m.pause_job().unwrap();
        thread::sleep(Duration::from_millis(200));
        let before = rec.lock().unwrap().len();
        thread::sleep(Duration::from_millis(300));
        let after = rec.lock().unwrap().len();
        assert!(after - before <= 2, "pausiert: keine Job-Zeilen mehr ({} -> {})", before, after);
        assert!(rec.lock().unwrap().iter().any(|l| l == "M5"));
        m.resume_job().unwrap();
        thread::sleep(Duration::from_millis(150));
        assert!(rec.lock().unwrap().iter().filter(|l| *l == "M4 S0").count() >= 2, "Laser-Befehl wiederhergestellt");
        m.stop_job().unwrap();
        assert!(wait_for(&ev, "machine-job-done", "\"aborted\":true", 2).is_some());
        thread::sleep(Duration::from_millis(100));
        assert!(rec.lock().unwrap().iter().any(|l| l == "M410"));
        m.shutdown();
    }

    /// Board, das eine Fahrt lange nicht bestätigt: der Stopp darf nicht darauf warten
    #[test]
    fn stop_goes_out_past_the_running_line() {
        let (to_tx, to_rx) = channel::<u8>();
        let (from_tx, from_rx) = channel::<u8>();
        let m_rec = Arc::new(Mutex::new(Vec::<String>::new()));
        let rec = m_rec.clone();
        thread::spawn(move || {
            let send = |s: &str| for b in s.bytes() { let _ = from_tx.send(b); };
            send("start\necho:Marlin 2.1.2.1\n");
            let (mut line, mut waiting) = (Vec::new(), 0);
            while let Ok(b) = to_rx.recv() {
                if b != b'\n' { line.push(b); continue; }
                let l = String::from_utf8_lossy(&line).to_string();
                line.clear();
                rec.lock().unwrap().push(l.clone());
                if l.starts_with("G1 X900") {
                    waiting += 1; // fährt minutenlang, noch kein "ok"
                } else if l == "M410" {
                    for _ in 0..waiting { send("ok\n"); } // die abgebrochene Fahrt wird zuerst bestätigt
                    waiting = 0;
                    send("ok\n");
                } else {
                    send("ok\n");
                }
            }
        });
        let (emit, ev) = collect();
        let m = Marlin::start(Box::new(FakeReader { rx: from_rx }), Box::new(FakeWriter { tx: to_tx }), true, emit);
        wait_for(&ev, "machine-welcome", "2.1.2.1", 2).unwrap();
        m.start_job(vec!["M3 S500".into(), "G1 X900 F100".into(), "G1 X0 F100".into()]).unwrap();
        let on_way = || m_rec.lock().unwrap().iter().any(|l| l.starts_with("G1 X900"));
        for _ in 0..200 { if on_way() { break; } thread::sleep(Duration::from_millis(10)); }
        assert!(on_way());
        m.stop_job().unwrap();
        for _ in 0..100 { if !m.stop_pending() { break; } thread::sleep(Duration::from_millis(10)); }
        assert!(!m.stop_pending(), "alle Antworten gezählt");
        // danach geht wieder eine Zeile, und genau ihre Antwort kommt an
        let id = m.send_line("G4 P1").unwrap();
        assert!(wait_for(&ev, "machine-line", &format!("\"kind\":\"ok\",\"id\":{}", id), 3).is_some());
        let r: Vec<String> = m_rec.lock().unwrap().iter().filter(|l| *l != "M114" && *l != "M115").cloned().collect();
        let at = r.iter().position(|l| l.starts_with("G1 X900")).unwrap();
        assert_eq!(r[at + 1..at + 4], ["M410".to_string(), "M5".into(), "G4 S1".into()], "{:?}", r);
        m.shutdown();
    }

    #[test]
    fn feed_override_steps() {
        let rec = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(rec.clone(), Arc::new(Mutex::new(0)));
        let (emit, ev) = collect();
        let m = Marlin::start(r, w, false, emit);
        wait_for(&ev, "machine-welcome", "", 2).unwrap();
        // +10 +10 +1 -1 -1 → 119 %; Reset → 100 %
        for b in [0x91u8, 0x91, 0x93, 0x94, 0x94] { m.realtime(b).unwrap(); }
        thread::sleep(Duration::from_millis(300));
        assert!(rec.lock().unwrap().iter().any(|l| l == "M220 S119"), "{:?}", rec.lock().unwrap());
        m.realtime(0x90).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert!(rec.lock().unwrap().iter().any(|l| l == "M220 S100"));
        // nie unter 10 %
        for _ in 0..30 { m.realtime(0x92).unwrap(); }
        m.realtime(0x94).unwrap();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(rec.lock().unwrap().iter().filter(|l| l.starts_with("M220")).last().map(|s| s.as_str()), Some("M220 S10"));
        m.shutdown();
    }
}
