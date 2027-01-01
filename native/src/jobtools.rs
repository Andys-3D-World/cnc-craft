//! POSITION & JOB IM REITER MASCHINE → FAHREN – wie src-ui/jobtoolw.rs der App:
//! ▢ Rahmen abfahren (nur Laser): den Bereich des Auftrags mit ausgeschaltetem Laser einmal umfahren;
//! ⌖ Auftrag hier starten: Bezugspunkt wählen, dann wird nur der Nullpunkt gesetzt (G10 L20 – keine Bewegung);
//! 📋 Einrichteblatt (sheetwin.rs). Auftrag = der geladene Job, sonst der G-Code der Zeichnung (currentLines der App).
//! Der Bereich (`bounds_of`) ist dieselbe Rechnung wie job_bounds der App, der Befehl kommt aus rules.rs („jobHereCommand“).
//!
//! Sicherheit (.claude/skills/machine-safety, nichts an einer echten Maschine ausprobiert): beides nur verbunden, ohne
//! Job und (Auftrag hier) im Stand. Der Rahmen schaltet vorher Spindel/Laser aus (M5, bei Umrichter über M8 auch M9),
//! fährt Zeile für Zeile mit Antwort-Warten im eigenen Faden (probeio.rs `Pio`) – ein Stopp, Reset oder Trennen
//! beendet ihn (die nächste Zeile geht nicht mehr hinaus). Marlin, Ruida und K40: `frame_seq_other`, ohne M5 wie in der App.
//! Derselbe Rahmen mit schwachem Laserlicht, solange man den Knopf hält: framelight.rs.
use crate::jsmath::to_fixed;
use crate::probeio::{limits_for, LimitHere, Pio, Watch};
use crate::protos::Conn;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, BORDER, DANGER, MUTED};
use crate::App;
use eframe::egui::{self, vec2, RichText, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub const JOB_ANCHOR_KEY: &str = "cnc_craft_job_anchor";
/// Bezug der neun Punkte: "job" = um den Auftrag, "sheet" = um die Platte (#27)
pub const JOB_REF_KEY: &str = "cnc_craft_job_anchor_ref";
pub const ANCHORS: [&str; 9] = ["tl", "tc", "tr", "ml", "mc", "mr", "bl", "bc", "br"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

fn is_js_space(ch: char) -> bool {
    (ch.is_whitespace() && ch != '\u{85}') || ch == '\u{feff}'
}

/// Wörter einer Zeile wie /([A-Z])\s*([-+]?\d*\.?\d+)/g
fn words(line: &str) -> Vec<(char, f64)> {
    let c: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_uppercase() {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && is_js_space(c[j]) {
            j += 1;
        }
        let start = j;
        if j < c.len() && (c[j] == '-' || c[j] == '+') {
            j += 1;
        }
        let int0 = j;
        while j < c.len() && c[j].is_ascii_digit() {
            j += 1;
        }
        let int_end = j;
        let mut end = None;
        if j < c.len() && c[j] == '.' && j + 1 < c.len() && c[j + 1].is_ascii_digit() {
            let mut k = j + 1;
            while k < c.len() && c[k].is_ascii_digit() {
                k += 1;
            }
            end = Some(k);
        } else if int_end > int0 {
            end = Some(int_end);
        }
        match end {
            Some(e) => {
                let s: String = c[start..e].iter().collect();
                out.push((c[i], s.parse::<f64>().unwrap_or(f64::NAN)));
                i = e;
            }
            None => i += 1,
        }
    }
    out
}

/// .replace(/\([^)]*\)/g, "").replace(/;.*$/, "")
fn strip_comments(raw: &str) -> String {
    let mut s = String::new();
    let mut rest = raw;
    while let Some(p) = rest.find('(') {
        match rest[p..].find(')') {
            Some(q) => {
                s.push_str(&rest[..p]);
                rest = &rest[p + q + 1..];
            }
            None => break,
        }
    }
    s.push_str(rest);
    if let Some(p) = s.find(';') {
        let tail = &s[p..];
        if !tail.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
            s.truncate(p);
        } else if let Some(last) = s.rfind(['\n', '\r', '\u{2028}', '\u{2029}']) {
            if let Some(q) = s[last..].find(';') {
                s.truncate(last + q);
            }
        }
    }
    s
}

/// Bereich, in dem wirklich gearbeitet wird (job_bounds der App): Fahrten G1/G2/G3, beim Laser nur mit Strahl an
pub fn bounds_of(lines: &[String], laser: bool) -> Option<Bounds> {
    let (mut x, mut y, mut abs, mut k, mut motion, mut on, mut s) = (0.0f64, 0.0f64, true, 1.0f64, 0.0f64, false, 0.0f64);
    let mut b: Option<Bounds> = None;
    let add = |b: &mut Option<Bounds>, px: f64, py: f64| match b {
        None => *b = Some(Bounds { x0: px, y0: py, x1: px, y1: py }),
        Some(v) => {
            v.x0 = v.x0.min(px);
            v.y0 = v.y0.min(py);
            v.x1 = v.x1.max(px);
            v.y1 = v.y1.max(py);
        }
    };
    for raw in lines {
        let line = strip_comments(raw).to_uppercase();
        let tr = line.trim_matches(is_js_space);
        if tr.is_empty() || tr.starts_with('$') {
            continue;
        }
        let mut w: std::collections::HashMap<char, f64> = std::collections::HashMap::new();
        let mut gs: Vec<f64> = Vec::new();
        for (l, v) in words(&line) {
            if l == 'G' {
                gs.push(v);
            } else {
                w.insert(l, v);
            }
        }
        for &g in &gs {
            if g == 0.0 || g == 1.0 || g == 2.0 || g == 3.0 {
                motion = g;
            } else if g == 90.0 {
                abs = true;
            } else if g == 91.0 {
                abs = false;
            } else if g == 20.0 {
                k = 25.4;
            } else if g == 21.0 {
                k = 1.0;
            }
        }
        if let Some(&m) = w.get(&'M') {
            if m == 3.0 || m == 4.0 {
                on = true;
            } else if m == 5.0 {
                on = false;
            }
        }
        if let Some(&v) = w.get(&'S') {
            s = v;
        }
        if gs.iter().any(|&g| g == 4.0 || g == 10.0 || g == 92.0 || g == 28.0 || g == 53.0) {
            continue;
        }
        if !w.contains_key(&'X') && !w.contains_key(&'Y') {
            continue;
        }
        let tx = match w.get(&'X') {
            Some(&v) => {
                if abs {
                    v * k
                } else {
                    x + v * k
                }
            }
            None => x,
        };
        let ty = match w.get(&'Y') {
            Some(&v) => {
                if abs {
                    v * k
                } else {
                    y + v * k
                }
            }
            None => y,
        };
        let working = motion != 0.0 && (!laser || (on && s > 0.0));
        if working {
            add(&mut b, x, y);
            add(&mut b, tx, ty);
            if (motion == 2.0 || motion == 3.0) && (w.contains_key(&'I') || w.contains_key(&'J')) {
                let iv = w.get(&'I').copied().filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0);
                let jv = w.get(&'J').copied().filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0);
                let cx = x + iv * k;
                let cy = y + jv * k;
                let r = (x - cx).hypot(y - cy);
                add(&mut b, cx - r, cy - r);
                add(&mut b, cx + r, cy + r);
            }
        }
        x = tx;
        y = ty;
    }
    b
}

/// (Math.round(v * 100) / 100).toFixed(2)
fn r2(v: f64) -> String {
    to_fixed(crate::jsmath::js_round(v * 100.0) / 100.0, 2)
}

fn bounds_json(b: &Bounds) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}

/// Rahmen der Platte im Bett (in mm wie der G-Code): gespeicherte Platte, sonst das ganze Bett
pub fn sheet_bounds(st: &Settings, mode: &str, bed: usize, bed_mm: [f64; 2]) -> Bounds {
    match crate::stockplate::Plate::load(st, mode, bed, bed_mm) {
        Some(p) if p.w > 0.0 && p.h > 0.0 => Bounds { x0: p.x, y0: p.y, x1: p.x + p.w, y1: p.y + p.h },
        _ => Bounds { x0: 0.0, y0: 0.0, x1: bed_mm[0], y1: bed_mm[1] },
    }
}

/// Bezugspunkt auf dem Rahmen (anchorPoint in rules.rs)
pub fn anchor_point(b: &Bounds, a: &str) -> (f64, f64) {
    let p = crate::rules::call(&[json!("anchorPoint"), bounds_json(b), json!(a)]);
    (p["x"].as_f64().unwrap_or(f64::NAN), p["y"].as_f64().unwrap_or(f64::NAN))
}

/// Nullpunkt-Befehl (jobHereCommand in rules.rs, geprüft wie hereCmd der App)
pub fn here_command(b: &Bounds, a: &str) -> Option<String> {
    let c = crate::rules::call(&[json!("jobHereCommand"), bounds_json(b), json!(a)]);
    let s = c.as_str()?.to_string();
    let ok = |v: &str| {
        let v = v.strip_prefix('-').unwrap_or(v);
        v.split_once('.').is_some_and(|(i, d)| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()) && d.len() == 3 && d.bytes().all(|b| b.is_ascii_digit()))
    };
    let rest = s.strip_prefix("G10 L20 P0 X")?;
    let (x, y) = rest.split_once(" Y")?;
    (ok(x) && ok(y)).then_some(s)
}

/// die vier Ecken des Rahmens; liegt das Teil schief, mitgedreht (run.rs `turn`)
fn corners(b: &Bounds, turn: f64) -> [(f64, f64); 4] {
    [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|p| if turn == 0.0 { p } else { crate::turnjob::turned(p, turn, [0.0; 2]) })
}

/// Nullpunkt-Befehl, wenn der Auftrag beim Start mitgedreht wird: der gewählte Punkt wandert mit
pub fn here_turned(b: &Bounds, a: &str, turn: f64) -> Option<String> {
    if turn == 0.0 {
        return here_command(b, a);
    }
    let (x, y) = crate::turnjob::turned(anchor_point(b, a), turn, [0.0; 2]);
    here_command(&Bounds { x0: x, y0: y, x1: x, y1: y }, "bl")
}

/// Fahrten des Rahmens (frame der App): Ecken, bei Drehachse an eigener A-Achse nur entlang der Drehachse
pub fn frame_lines(b: &Bounds, a_axis: bool, along_y: bool, turn: f64) -> Vec<String> {
    let pts: Vec<(f64, f64)> = if !a_axis {
        let c = corners(b, turn);
        vec![c[0], c[1], c[2], c[3], c[0]]
    } else if along_y {
        vec![(0.0, b.y0), (0.0, b.y1), (0.0, b.y0)]
    } else {
        vec![(b.x0, 0.0), (b.x1, 0.0), (b.x0, 0.0)]
    };
    // G21: Rahmen ist in mm gerechnet – ein Zoll-Job (G20) davor lässt die Maschine sonst in Zoll
    pts.into_iter()
        .map(|(px, py)| {
            if !a_axis {
                format!("G21 G90 G0 X{} Y{}", r2(px), r2(py))
            } else if along_y {
                format!("G21 G90 G0 Y{}", r2(py))
            } else {
                format!("G21 G90 G0 X{}", r2(px))
            }
        })
        .collect()
}

/// Gewölbtes Teil (curved.rs): Der Laserkopf steht vielleicht seitlich tiefer als die Kuppe. Vor dem Rahmen hebt er auf die
/// höchste Stelle des Auftrags, nie nach unten. Ok(None) = nicht nötig, Err = nötig, aber die Lage ist unbekannt
pub fn frame_lift(mode: &str, lines: &[String], z: Option<f64>) -> Result<Option<f64>, ()> {
    if mode != "laser" || !crate::curved::rides(lines) {
        return Ok(None);
    }
    let top = lines.iter().flat_map(|l| crate::run::word_values(l, 'Z')).fold(f64::MIN, f64::max);
    z.filter(|z| z.is_finite()).map(|z| (z < top - 0.001).then_some(top)).ok_or(())
}

/// Die Ecken des Rahmens im Maschinenraum (für die Prüfung der Grenzen); mit Drehachse zählt nur die gerade Achse
pub fn frame_corners(b: &Bounds, a_axis: bool, along_y: bool, turn: f64, mpos: [f64; 3], wpos: [f64; 3]) -> Vec<[Option<f64>; 3]> {
    let (ox, oy) = (mpos[0] - wpos[0], mpos[1] - wpos[1]);
    corners(b, if a_axis { 0.0 } else { turn }).iter().map(|(x, y)| [(!a_axis || !along_y).then_some(x + ox), (!a_axis || along_y).then_some(y + oy), None]).collect()
}

/// Ablauf des Rahmens im eigenen Faden (GRBL): Spindel/Laser aus, dann die Ecken; false = abgebrochen.
/// Vor jeder Zeile: gestoppt (Stopp, Reset, Trennen)? Dann geht nichts mehr hinaus.
pub fn frame_seq(io: &Pio, m9: bool, lines: &[String]) -> bool {
    if m9 && !io.stopped() {
        io.send_and_wait("M9", 4000.0, true);
    }
    if !io.stopped() {
        io.send_and_wait("M5", 4000.0, true);
    }
    for l in lines {
        if io.stopped() || !io.send_and_wait(l, 8000.0, true).ok {
            io.log(io.tx.t("frame.failed"));
            return false;
        }
    }
    io.log(io.tx.t("frame.done"));
    true
}

/// Rahmen bei Marlin, Ruida und K40: nur die Ecken, wie in der App (kein M5 – das geht dort nur an GRBL). Die Module
/// übersetzen die Zeilen selbst. Eine Ecke nach der anderen; nach Stopp, Trennen oder ohne Antwort geht nichts mehr hinaus
pub fn frame_seq_other(conn: &Conn, w: &Watch, stopped: &dyn Fn() -> bool, lines: &[String]) -> bool {
    // Ruida und K40 antworten erst, wenn die Fahrt fertig ist
    let wait = Duration::from_secs(if conn.protocol() == "marlin" { 8 } else { 40 });
    lines.iter().all(|l| {
        let Ok(id) = conn.send_line_unless(l, stopped) else { return false };
        let end = Instant::now() + wait;
        while id != 0 {
            if let Some(a) = w.take_ack(id) {
                return a.ok;
            }
            if stopped() || !conn.is_alive() || Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    })
}

/// Ein geprüfter Rahmen: die Ecken als Zeilen (G0) und was vorher nötig ist
pub struct Frame {
    pub pts: Vec<String>,
    /// erst so hoch (gewölbtes Teil), None = nicht nötig
    pub lift: Option<f64>,
    /// Umrichter am Kühlmittel-Ausgang: vor M5 auch M9
    pub m9: bool,
    pub(crate) b: Bounds,
    pub(crate) a_axis: bool,
    pub(crate) along_y: bool,
    pub(crate) turn: f64,
}

impl Frame {
    pub fn lift_line(&self) -> Option<String> {
        self.lift.map(|z| format!("G21 G90 G0 Z{}", r2(z)))
    }

    /// Jede Ecke gegen die Maschinengrenzen, bevor etwas fährt (wie beim Antasten und beim Start): Ok(Hinweise) oder Err(warum nicht)
    pub fn limits(&self, h: &LimitHere, tx: &Texts) -> Result<Vec<String>, String> {
        let mut corners = frame_corners(&self.b, self.a_axis, self.along_y, self.turn, h.mpos, h.wpos);
        if let Some(z) = self.lift {
            corners.iter_mut().for_each(|c| c[2] = Some(z + h.mpos[2] - h.wpos[2]));
        }
        limits_for(&corners, h, tx)
    }
}

/// Fenster „Auftrag hier starten“
pub struct HereWin {
    /// Rahmen um den Auftrag
    job: Bounds,
    /// Rahmen um die Platte (gespeicherte Platte des Bettes, sonst das Bett)
    sheet: Bounds,
    /// true = die neun Punkte liegen auf der Platte
    on_sheet: bool,
    b: Bounds,
    anchor: String,
    hint: String,
    laser: bool,
    /// Zeile unter der Auswahl (Fehler rot)
    err: String,
}

#[derive(Default)]
pub struct JobToolsUi {
    pub here: Option<HereWin>,
    /// Rahmen oder Nullpunkt-Befehl läuft: Meldungen und (Nullpunkt) Ergebnis
    rx: Option<Receiver<Msg>>,
    /// Rahmen mit Laserlicht (framelight.rs)
    pub(crate) light: crate::framelight::LightUi,
}

enum Msg {
    Log(String),
    /// Nullpunkt gesetzt (true) oder nicht
    Here(bool),
}

impl App {
    fn jt_mode(&self) -> String {
        self.project.bed_mode(self.project.active).to_string()
    }
    /// canCommand der App (ohne „pausiert“: im Probestück gehen Handzeilen während eines Jobs nicht)
    /// Rahmen abfahren oder „Auftrag hier starten“ ist unterwegs
    pub(crate) fn jt_running(&self) -> bool {
        self.jt.rx.is_some()
    }

    pub(crate) fn jt_can(&self) -> bool {
        self.link.connected() && !self.link.has_job()
    }

    /// Der geladene Job, sonst der G-Code der Zeichnung: (Zeilen, Name) oder die Meldung, warum es keinen gibt
    fn jt_current(&self) -> Result<(Vec<String>, String), String> {
        if let Some(j) = self.runner.job.as_ref().filter(|j| !j.lines.is_empty()) {
            return Ok((j.lines.to_vec(), j.name.clone()));
        }
        let st = Settings::load();
        let grbl = self.link.connected().then_some(&self.link.settings);
        let made = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl }.make().map_err(|r| self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]))?;
        match made.gcode {
            Some(g) if made.none.is_empty() => Ok((g.split('\n').map(String::from).collect(), self.tx.t("sim.currentDesign"))),
            _ => Err(crate::texts::plain(&made.none)),
        }
    }

    pub(crate) fn jt_spawn(&mut self, ctx: &egui::Context, f: impl FnOnce(&Pio) -> Option<bool> + Send + 'static) {
        let Some(m) = self.link.handle() else {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        };
        let (tx, rx) = channel::<Msg>();
        let (t2, c) = (tx.clone(), ctx.clone());
        let io = Pio::new(m, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = t2.send(Msg::Log(s));
            c.request_repaint();
        }));
        let c = ctx.clone();
        std::thread::spawn(move || {
            if let Some(ok) = f(&io) {
                let _ = tx.send(Msg::Here(ok));
            }
            c.request_repaint();
        });
        self.jt.rx = Some(rx);
    }

    pub fn jt_poll(&mut self) {
        let msgs: Vec<Msg> = match &self.jt.rx {
            Some(rx) => rx.try_iter().collect(),
            None => return,
        };
        let mut done = false;
        for m in msgs {
            match m {
                Msg::Log(s) => self.log(s),
                Msg::Here(ok) => {
                    done = true;
                    let laser = self.jt.here.as_ref().is_some_and(|h| h.laser);
                    if ok {
                        self.jt.here = None;
                        self.log(self.tx.t(if laser { "jobhere.done" } else { "jobhere.doneOther" }));
                    } else if let Some(h) = self.jt.here.as_mut() {
                        h.err = self.tx.t("jobhere.failed");
                    }
                }
            }
        }
        // Faden fertig (Kanal zu)?
        if done || self.jt.rx.as_ref().is_some_and(|rx| matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected))) {
            self.jt.rx = None;
        }
    }

    /// ▢ Rahmen abfahren
    pub(crate) fn job_frame(&mut self, ctx: &egui::Context) {
        let Some(f) = self.frame_ready() else { return };
        if !self.link.is_grbl() {
            let pts = f.lift_line().into_iter().chain(f.pts).collect();
            self.frame_other(ctx, pts);
            return;
        }
        let s = self.link.watch.snap();
        let here = LimitHere { settings: &self.link.settings, mpos: s.mpos, wpos: s.wpos, home_lost: self.link.home_lost() };
        if s.reports > 0 {
            match f.limits(&here, &self.tx) {
                Ok(warn) => warn.into_iter().for_each(|w| self.log(w)),
                Err(e) => {
                    self.log(e);
                    return;
                }
            }
        }
        self.jt_spawn(ctx, move |io| {
            let m9 = f.m9;
            frame_seq(io, m9, &f.lift_line().into_iter().chain(f.pts).collect::<Vec<_>>());
            None
        });
    }

    /// Darf die Maschine jetzt den Rahmen fahren, und welchen? None = nein, der Grund steht in der Konsole
    pub(crate) fn frame_ready(&mut self) -> Option<Frame> {
        // der neue Job wird noch gerechnet: der Rahmen ginge um den alten
        if let Some(t) = self.work_start_wait() {
            self.log(t);
            return None;
        }
        let mode = self.jt_mode();
        if mode == "lathe" {
            self.log(self.tx.t("lathe.noMove"));
            return None;
        }
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return None;
        }
        if !self.jt_can() || self.jt.rx.is_some() {
            self.log(self.tx.t("m.why.job running"));
            return None;
        }
        let (lines, label) = match self.jt_current() {
            Ok(v) => v,
            Err(none) => {
                self.log(none);
                return None;
            }
        };
        let Some(b) = bounds_of(&lines, true) else {
            self.log(self.tx.t("frame.empty"));
            return None;
        };
        // nie neben einem anderen Ablauf (Antasten, Makro, Werkzeugwechsel, Testschuss) und nur aus dem Stillstand
        if let Some(t) = self.busy_text() {
            self.log(t);
            return None;
        }
        if self.link.is_grbl() {
            let st = self.link.watch.snap().state;
            if (!st.is_empty() && st != "Idle") || self.link.is_braking() {
                self.log(self.tx.tv("m.jogNotIdle", &[("s", self.state_text())]));
                return None;
            }
        }
        self.log(self.tx.tv("frame.start", &[("w", r2(b.x1 - b.x0)), ("h", r2(b.y1 - b.y0)), ("label", label)]));
        let st = Settings::load();
        // Umrichter am Kühlmittel-Ausgang (Fräse, spindlestart.rs): auch M9, sonst läuft die Spindel weiter
        let m9 = self.project.machine_mode(self.project.active) == "mill" && crate::spindlestart::stored(st.get(crate::spindlestart::KEY).as_deref()).m8;
        let rot = crate::rpjob::rotary_load(&st);
        let a_axis = crate::shapes::truthy(rot.get("on")) && rot["axis"].as_str() == Some("a") && mode != "plasma" && mode != "lathe";
        let along_y = rot["along"].as_str() == Some("y");
        let turn = self.runner.turn;
        let pts = frame_lines(&b, a_axis, along_y, turn);
        let Ok(lift) = frame_lift(&mode, &lines, self.link.wpos.map(|w| w[2])) else {
            self.log(self.tx.t("frame.failed"));
            return None;
        };
        Some(Frame { pts, lift, m9, b, a_axis, along_y, turn })
    }

    /// Rahmen bei Marlin, Ruida und K40 (im eigenen Faden wie `jt_spawn`)
    fn frame_other(&mut self, ctx: &egui::Context, pts: Vec<String>) {
        let Some(conn) = self.link.any_handle() else {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        };
        let (tx, rx) = channel::<Msg>();
        let (watch, stops, texts, c) = (self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), ctx.clone());
        let s0 = stops.load(Ordering::SeqCst);
        std::thread::spawn(move || {
            let ok = frame_seq_other(&conn, &watch, &|| stops.load(Ordering::SeqCst) != s0, &pts);
            let _ = tx.send(Msg::Log(texts.t(if ok { "frame.done" } else { "frame.failed" })));
            c.request_repaint();
        });
        self.jt.rx = Some(rx);
    }

    /// ⌖ Auftrag hier starten: prüfen, dann das Fenster öffnen
    fn job_here(&mut self) {
        let mode = self.jt_mode();
        if mode == "lathe" {
            self.log(self.tx.t("lathe.noMove"));
            return;
        }
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if self.link.protocol() != "grbl" {
            self.log(self.tx.t("jobhere.grblOnly"));
            return;
        }
        let st = Settings::load();
        if crate::shapes::truthy(crate::rpjob::rotary_load(&st).get("on")) {
            self.log(self.tx.t("jobhere.noRotary"));
            return;
        }
        if !self.jt_can() || self.jt.rx.is_some() {
            self.log(self.tx.t("m.why.job running"));
            return;
        }
        // Fräsen + Laser: Schritt 2 hat den Nullpunkt von Schritt 1, sonst passen beide nicht zusammen
        if self.project.laser_step() || self.runner.job.as_ref().is_some_and(|j| j.step == 2) {
            self.log(self.tx.t("lst.jobHere"));
            return;
        }
        // Zweiseitig, Rückseite: X/Y-Null bleibt von der Vorderseite
        if self.two_back_blocks() {
            self.log(self.tx.t("two.jobHereBack"));
            return;
        }
        let (lines, label) = match self.jt_current() {
            Ok(v) => v,
            Err(none) => {
                self.log(none);
                return;
            }
        };
        let laser = mode == "laser";
        let Some(b) = bounds_of(&lines, laser) else {
            self.log(self.tx.t("frame.empty"));
            return;
        };
        let anchor = st.get(JOB_ANCHOR_KEY).filter(|v| ANCHORS.contains(&v.as_str())).unwrap_or_else(|| "bl".into());
        let hint = self.tx.tv("jobhere.hint", &[("w", r2(b.x1 - b.x0)), ("h", r2(b.y1 - b.y0)), ("label", label)]);
        let sheet = sheet_bounds(&st, self.project.machine_mode(self.project.active), self.project.active, self.project.bed);
        let on_sheet = crate::natstore::Store::load().get(JOB_REF_KEY) == Some("sheet");
        self.jt.here = Some(HereWin { job: b, sheet, on_sheet, b: if on_sheet { sheet } else { b }, anchor, hint, laser, err: String::new() });
    }

    /// OK im Fenster: noch einmal prüfen, dann nur den Nullpunkt setzen
    fn job_here_ok(&mut self, ctx: &egui::Context) {
        let Some(h) = self.jt.here.as_mut() else { return };
        let st = self.link.state.split(':').next().unwrap_or("").to_string();
        if !(self.link.connected() && !self.link.has_job()) || (!st.is_empty() && st != "Idle") || self.jt.rx.is_some() {
            h.err = self.tx.tv("m.jogNotIdle", &[("s", st)]);
            return;
        }
        let mut own = crate::natstore::Store::load();
        own.set(JOB_ANCHOR_KEY, h.anchor.clone());
        own.set(JOB_REF_KEY, if h.on_sheet { "sheet" } else { "job" }.to_string());
        let _ = own.save();
        let Some(cmd) = here_turned(&h.b, &h.anchor, self.runner.turn) else {
            h.err = self.tx.t("jobhere.failed");
            return;
        };
        h.err.clear();
        self.link.note_zero([true, true, false]);
        // erst G21 (eigene Zeile, auch für Marlin): nach einem Programm in Zoll zählten die Millimeter sonst als Zoll
        self.jt_spawn(ctx, move |io| Some(io.send_and_wait("G21", 4000.0, true).ok && io.send_and_wait(&cmd, 4000.0, true).ok));
    }

    pub fn job_here_window(&mut self, ctx: &egui::Context) {
        self.jt_poll();
        let Some(h) = self.jt.here.as_ref() else { return };
        let mut open = true;
        let (mut ok, mut close) = (false, false);
        let mut pick: Option<&'static str> = None;
        let mut on_sheet = h.on_sheet;
        let tx = &self.tx;
        let (px, py) = anchor_point(&h.b, &h.anchor);
        let b = h.b;
        let info = tx.tv("jobhere.info", &[("l", r2(px - b.x0)), ("r", r2(b.x1 - px)), ("d", r2(py - b.y0)), ("u", r2(b.y1 - py))]);
        let busy = self.jt.rx.is_some();
        egui::Window::new(tx.t("jobhere.title")).id(egui::Id::unique("job-here-panel")).open(&mut open).collapsible(false).resizable(false).default_width(340.0).show(ctx, |ui| {
            ui.add(egui::Label::new(RichText::new(&h.hint).font(theme::font(9.8, W::Regular)).color(MUTED)).wrap());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tx.t("jobhere.ref")).font(theme::font(9.8, W::Semi)));
                ui.add_space(8.0);
                ui.selectable_value(&mut on_sheet, false, tx.t("jobhere.refJob"));
                ui.selectable_value(&mut on_sheet, true, tx.t("jobhere.refSheet")).on_hover_text(tx.t("jobhere.refSheetTip"));
            });
            if on_sheet {
                ui.add(egui::Label::new(RichText::new(tx.tv("jobhere.sheetSize", &[("w", r2(h.sheet.x1 - h.sheet.x0)), ("h", r2(h.sheet.y1 - h.sheet.y0))])).font(theme::font(9.4, W::Regular)).color(MUTED)).wrap());
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tx.t("jobhere.anchor")).font(theme::font(9.8, W::Semi)));
                ui.add_space(8.0);
                // 3 × 3 Punkte auf dem Rahmen
                let (r, _) = ui.allocate_exact_size(vec2(3.0 * 28.0 + 2.0 * 4.0 + 10.0, 3.0 * 28.0 + 2.0 * 4.0 + 10.0), Sense::hover());
                ui.painter().rect_stroke(r, 6, Stroke::new(1.0, BORDER), StrokeKind::Inside);
                for (i, a) in ANCHORS.iter().enumerate() {
                    let (row, col) = (i / 3, i % 3);
                    let cell = egui::Rect::from_min_size(r.min + vec2(5.0 + col as f32 * 32.0, 5.0 + row as f32 * 32.0), vec2(28.0, 28.0));
                    let resp = ui.interact(cell, egui::Id::unique(("jh-pick", *a)), Sense::click());
                    let on = h.anchor == *a;
                    let p = ui.painter();
                    p.rect(cell, 5, if on { ACCENT } else { egui::Color32::TRANSPARENT }, Stroke::new(1.0, if on || resp.hovered() { ACCENT } else { BORDER }), StrokeKind::Inside);
                    p.circle_filled(cell.center(), 3.5, if on { egui::Color32::WHITE } else { MUTED });
                    if resp.on_hover_text(*a).clicked() {
                        pick = Some(a);
                    }
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(&info).font(theme::font(9.6, W::Regular)));
            if !h.err.is_empty() {
                ui.add(egui::Label::new(RichText::new(&h.err).font(theme::font(9.6, W::Semi)).color(DANGER)).wrap());
            }
            ui.add(egui::Label::new(RichText::new(tx.t(if h.laser { "jobhere.note" } else { "jobhere.noteOther" })).font(theme::font(9.2, W::Regular)).color(MUTED)).wrap());
            (close, ok) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &format!("✓ {}", tx.t("jobhere.run")), !busy, |_| {});
        });
        if let Some(h) = self.jt.here.as_mut() {
            if let Some(a) = pick {
                h.anchor = a.to_string();
                h.err.clear();
            }
            if on_sheet != h.on_sheet {
                h.on_sheet = on_sheet;
                h.b = if on_sheet { h.sheet } else { h.job };
                h.err.clear();
            }
        }
        if !open || close {
            self.jt.here = None;
            return;
        }
        if ok {
            self.job_here_ok(ctx);
        }
    }

    /// Abschnitt „Position & Job“ (nicht bei der Drehbank)
    pub fn position_job_section(&mut self, ui: &mut egui::Ui) {
        let mode = self.jt_mode();
        if mode == "lathe" {
            return;
        }
        let proto = if self.link.connected() { self.link.protocol() } else { self.saved_proto() };
        let t = self.tx.t("rp.positionJob");
        crate::rpsect::show(ui, "rp.positionJob", &t, true, |ui| self.position_job_body(ui, &mode, proto));
    }

    fn position_job_body(&mut self, ui: &mut egui::Ui, mode: &str, proto: &str) {
        let w = ui.available_width();
        let ctx = ui.ctx().clone();
        if mode == "laser" {
            let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("frame"), &self.tx.t("frame.btn"), self.jt.rx.is_none());
            if r.on_hover_text(self.tx.t("frame.tip")).clicked() {
                self.job_frame(&ctx);
            }
            if proto == "grbl" {
                self.light_rows(ui);
            }
        }
        if proto != "ruida" && proto != "k40" {
            self.turn_row(ui, w);
            let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("jobHere"), &self.tx.t("jobhere.title"), self.jt.rx.is_none());
            if r.on_hover_text(self.tx.t("jobhere.tip")).clicked() {
                self.job_here();
            }
        }
        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("clipboard"), &self.tx.t("sheet.btn"), true);
        if r.on_hover_text(self.tx.t("sheet.tip")).clicked() {
            self.sheet_open();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::machine::RT_STATUS;
    use crate::texts::LANGS;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn l(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }

    /// #27: the nine points can lie on the sheet; centre of a 600 × 400 sheet at 20/10 → zero there, never on the job
    #[test]
    fn job_here_on_the_sheet_centre() {
        let sheet = Bounds { x0: 20.0, y0: 10.0, x1: 620.0, y1: 410.0 };
        assert_eq!(here_command(&sheet, "mc").as_deref(), Some("G10 L20 P0 X320.000 Y210.000"));
        assert_eq!(here_command(&sheet, "bl").as_deref(), Some("G10 L20 P0 X20.000 Y10.000"));
        let st = Settings::from_map(Default::default());
        assert_eq!(sheet_bounds(&st, "mill", 0, [300.0, 200.0]), Bounds { x0: 0.0, y0: 0.0, x1: 300.0, y1: 200.0 });
    }

    #[test]
    fn bounds_like_the_app() {
        // Laser: nur Fahrten mit Strahl an zählen, Eilgang nie
        let g = l("G21 G90\nG0 X5 Y5\nM3 S0\nG1 X50 Y5 F1000\nS500\nG1 X10 Y10\nG1 X40 Y30 (Kommentar X999)\nM5\nG1 X100 Y100\n");
        assert_eq!(bounds_of(&g, true), Some(Bounds { x0: 10.0, y0: 5.0, x1: 50.0, y1: 30.0 }));
        // Fräse: jede G1/G2/G3 zählt; Zoll, relativ, Bogen mit Mittelpunkt
        let m = l("G20 G90\nG1 X1 Y1\nG91\nG1 X1\nG90 G21\nG2 X20 Y10 I5 J0\n$H\nG53 G0 X-300\n");
        let b = bounds_of(&m, false).unwrap();
        assert_eq!((b.x0, b.y0), (0.0, 0.0));
        // Zoll 25,4 + relativ 25,4 = 50,8; Bogen um (55,8|25,4) mit r 5
        assert!((b.x1 - 60.8).abs() < 1e-9 && (b.y1 - 30.4).abs() < 1e-9, "{b:?}");
        assert_eq!(bounds_of(&l("G0 X10 Y10\n"), false), None);
    }

    #[test]
    fn frame_and_here_commands() {
        let b = Bounds { x0: 10.0, y0: 5.0, x1: 50.0, y1: 30.0 };
        assert_eq!(frame_lines(&b, false, false, 0.0), ["G21 G90 G0 X10.00 Y5.00", "G21 G90 G0 X50.00 Y5.00", "G21 G90 G0 X50.00 Y30.00", "G21 G90 G0 X10.00 Y30.00", "G21 G90 G0 X10.00 Y5.00"]);
        assert_eq!(frame_lines(&b, true, true, 0.0), ["G21 G90 G0 Y5.00", "G21 G90 G0 Y30.00", "G21 G90 G0 Y5.00"]);
        assert_eq!(frame_lines(&b, true, false, 0.0), ["G21 G90 G0 X10.00", "G21 G90 G0 X50.00", "G21 G90 G0 X10.00"]);
        assert_eq!(here_command(&b, "bl").as_deref(), Some("G10 L20 P0 X10.000 Y5.000"));
        assert_eq!(here_command(&b, "mc").as_deref(), Some("G10 L20 P0 X30.000 Y17.500"));
        assert_eq!(anchor_point(&b, "tr"), (50.0, 30.0));
    }

    /// Schein-Board: genau diese Zeilen in dieser Reihenfolge (M5 vor dem ersten Eck); ein Stopp mittendrin beendet den Rahmen
    #[test]
    fn frame_sends_what_the_app_sends_and_stops_on_stop() {
        let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        let h = link.handle().unwrap();
        let t0 = Instant::now();
        while link.watch.snap().reports == 0 {
            let _ = h.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(3), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(h, link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(move |s| o.lock().unwrap().push(s)));
        let bx = Bounds { x0: 1.0, y0: 2.0, x1: 3.0, y1: 4.0 };
        let lines = frame_lines(&bx, false, false, 0.0);
        assert!(frame_seq(&io, true, &lines));
        let sent = b.log.lock().unwrap().clone();
        let mut want = vec!["M9".to_string(), "M5".to_string()];
        want.extend(lines.iter().cloned());
        assert_eq!(sent, want);
        assert_eq!(out.lock().unwrap().last().map(String::as_str), Some(Texts::new("en").t("frame.done").as_str()));
        // Stopp vor dem Start: nichts geht mehr hinaus außer dem Stopp selbst
        b.log.lock().unwrap().clear();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(|_| {}));
        link.stop().unwrap();
        assert!(!frame_seq(&io, false, &lines));
        assert!(b.log.lock().unwrap().iter().all(|l| l.starts_with('<')), "{:?}", b.log.lock().unwrap());
    }

    /// Stopp gleich nach dem Losfahren: Der letzte Statusbericht sagt noch „Idle“. Trotzdem hält die Maschine an und fährt
    /// die schon geschickten Ecken nicht mehr ab
    #[test]
    fn stop_right_after_the_start_ends_the_frame() {
        for close in [false, true] {
            let (b, rd, wr) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
            let mut link = Link::default();
            link.attach(rd, wr);
            let h = link.handle().unwrap();
            let tx = Texts::new("en");
            let t0 = Instant::now();
            while link.state != "Idle" {
                let _ = h.realtime(RT_STATUS);
                link.poll(&tx);
                assert!(t0.elapsed() < Duration::from_secs(3), "no status");
                std::thread::sleep(Duration::from_millis(10));
            }
            let io = Pio::new(h, link.watch.clone(), link.stop_counter(), Texts::new("en"), Box::new(|_| {}));
            let bx = Bounds { x0: 100.0, y0: 0.0, x1: 250.0, y1: 150.0 };
            assert!(frame_seq(&io, false, &frame_lines(&bx, false, false, 0.0)));
            // Stopp-Knopf oder Trennen
            if close {
                link.close();
            } else {
                link.stop().unwrap();
            }
            let t0 = Instant::now();
            while !b.lines().iter().any(|l| l == "<0x18>") {
                assert!(t0.elapsed() < Duration::from_secs(4), "still driving ({close}): {:?}", b.lines());
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(b.pos()[0] < 250.0, "{:?}", b.pos());
        }
    }

    /// Gewölbtes Teil: Der Rahmen hebt den Kopf vorher über die Kuppe, aber nie nach unten und nie bei unbekannter Lage
    #[test]
    fn a_curved_part_lifts_before_the_frame() {
        let l = |t: &str| t.lines().map(String::from).collect::<Vec<_>>();
        let g = l("G0 Z1\nG0 X0 Y0\nG0 Z-9 (Z50)\nG1 X5 Y0 Z-7.5 S300 F900\nG1 X9 Y0 Z-6\nG0 Z1");
        assert_eq!((frame_lift("laser", &g, Some(-9.0)), frame_lift("laser", &g, Some(1.0)), frame_lift("laser", &g, Some(30.0)), frame_lift("laser", &g, None)), (Ok(Some(1.0)), Ok(None), Ok(None), Err(())));
        assert_eq!((frame_lift("mill", &g, None), frame_lift("laser", &l("G0 X0 Y0\nG1 X5 S3"), None)), (Ok(None), Ok(None)));
    }

    /// Ecken im Maschinenraum: Nullpunkt dazu, und mit Drehachse nur die gerade Achse. Zu weit = es fährt nichts
    #[test]
    fn frame_corners_meet_the_machine_limits() {
        let b = Bounds { x0: 0.0, y0: 0.0, x1: 100.0, y1: 50.0 };
        let (mpos, wpos) = ([-250.0, -150.0, -1.0], [10.0, 0.0, 0.0]);
        let c = frame_corners(&b, false, false, 0.0, mpos, wpos);
        assert_eq!((c.len(), c[0], c[2]), (4, [Some(-260.0), Some(-150.0), None], [Some(-160.0), Some(-100.0), None]));
        assert_eq!(frame_corners(&b, true, true, 0.0, mpos, wpos)[2], [None, Some(-100.0), None]);
        assert_eq!(frame_corners(&b, true, false, 0.0, mpos, wpos)[2], [Some(-160.0), None, None]);
        let settings = [("$130", "300"), ("$131", "200"), ("$132", "80"), ("$22", "1"), ("$23", "0"), ("$27", "1")].map(|(k, v)| (k.to_string(), v.to_string())).into();
        let t = Texts::new("en");
        let fits = |wpos: [f64; 3]| limits_for(&frame_corners(&b, false, false, 0.0, mpos, wpos), &LimitHere { settings: &settings, mpos, wpos, home_lost: false }, &t).is_ok();
        assert!(fits(wpos));
        assert!(!fits([80.0, 0.0, 0.0]), "links über den Rand");
    }

    #[test]
    fn job_tool_texts_exist_in_every_language() {
        for (lang, _) in LANGS {
            let t = Texts::new(lang);
            for k in ["rp.positionJob", "frame.btn", "frame.tip", "frame.start", "frame.done", "frame.failed", "frame.empty", "frame.light", "frame.lightTip", "frame.lightPower", "frame.lightPowerTip", "frame.lightMode", "frame.lightOn", "frame.lightStop", "lf.safety", "lf.timeout", "jobhere.title", "jobhere.tip", "jobhere.run", "jobhere.hint", "jobhere.anchor", "jobhere.info", "jobhere.note", "jobhere.noteOther", "jobhere.done", "jobhere.doneOther", "jobhere.failed", "jobhere.grblOnly", "jobhere.noRotary", "two.jobHereBack", "sheet.btn", "sheet.tip"] {
                assert!(t.has(k), "{lang}: {k}");
            }
        }
    }
}
