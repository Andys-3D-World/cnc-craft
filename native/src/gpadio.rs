//! GAMEPAD-FAHREN IM PROBESTÜCK – Takt wie src-ui/gpad.rs (gpad_tick, drive, run, retry_cancel) und src/gamepad.ts
//! (stopDrive, sendCancel, stopAndDisarm). Regeln und Rechnungen unverändert aus src-tauri/src/jogrules.rs, Lesen des
//! Controllers aus src-tauri/src/gamepad.rs (gilrs) – beide hier eingebunden.
//!
//! Der Takt läuft in einem eigenen Faden (alle 50 ms, TICK_MS der App), nicht im Bild-Takt: hängt die Oberfläche,
//! wird ihr Stand („Fenster vorn“, offene Rückfrage, Job …) zu alt und zählt wie „Fenster nicht vorn“ – die Fahrt hält an.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – NICHT an einer echten Maschine ausprobiert:
//!  - Totmann: gefahren wird nur, solange der Totmann-Knopf gehalten ist; Loslassen, Stick in der Mitte, Gamepad weg,
//!    Fenster nicht vorn, Job, Alarm, Trennen, Fehler einer Zeile → sofort 0x85 (Jog-Abbruch), wie stopDrive.
//!  - Jeder Stopp (Stopp-Zähler in mach.rs) beendet die Fahrt und entwaffnet die Sticks; erst zurück in die Mitte.
//!  - Schritte sind kurz (0,1 s), höchstens 4 unterwegs, und an Bett und Verfahrweg ($130–$132, referenziert) gekürzt
//!    (plan_hold_step + travel_box + jog_bed aus jogrules.rs) – geprüft, bevor eine Zeile hinausgeht.
//!  - Ein Job startet nie vom Gamepad allein: nur nach Rückfrage auf dem Bildschirm (die Oberfläche fragt).
use crate::gamepad::PadSnapshot;
use crate::jogrules::{self, ACTIONS, SPEED_LEVELS, STEP_S};
use crate::probeio::Watch;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const KEY: &str = "cnc_craft_gamepad";
pub const TICK_MS: u64 = 50;
pub const MAX_INFLIGHT: usize = 4;
/// älter darf der Stand der Oberfläche nicht sein (sonst „Fenster nicht vorn“)
pub const CTX_MAX_AGE: Duration = Duration::from_millis(300);
/// sendAndWait(line, 3000) der App
const STEP_WAIT_MS: f64 = 3000.0;

/// Was die Oberfläche jedes Bild meldet (context() der App plus was der Takt sonst aus dem Fenster liest)
#[derive(Clone, Debug)]
pub struct Ctx {
    pub cfg: Value,
    /// Abschnitt offen: auch ohne „Gamepad nutzen“ lesen (für die Anzeige)
    pub wanted: bool,
    pub connected: bool,
    /// "grbl" bei GRBL-Familie, sonst das Protokoll
    pub protocol: String,
    pub job_active: bool,
    pub job_paused: bool,
    pub job_loaded: bool,
    pub busy: bool,
    pub dialog: bool,
    pub focused: bool,
    /// Bettgröße in mm (bedSizeMm)
    pub bed: (f64, f64),
    /// referenziert und nicht verloren (homed in travelEnv) und FluidNC ohne gesehene Referenzfahrt (unsure)
    pub homed: bool,
    pub unsure: bool,
    pub at: Instant,
}

impl Default for Ctx {
    fn default() -> Self {
        Ctx {
            cfg: jogrules::default_config(),
            wanted: false,
            connected: false,
            protocol: String::new(),
            job_active: false,
            job_paused: false,
            job_loaded: false,
            busy: false,
            dialog: false,
            focused: false,
            bed: (0.0, 0.0),
            homed: false,
            unsure: false,
            at: Instant::now(),
        }
    }
}

/// Was die Maschine gerade meldet (machine.status / machine.settings)
pub struct MachView<'a> {
    pub state: String,
    pub mpos: [f64; 3],
    pub wpos: [f64; 3],
    pub setting: &'a dyn Fn(&str) -> Option<String>,
}

/// Was der Takt nach außen tut (im Faden: an die Maschine; im Test: an die Schein-Steuerung)
pub trait PadIo {
    /// Echtzeit-Byte (0x85)
    fn realtime(&mut self, b: u8);
    /// Zeile schicken; Kennung zum Warten auf ok (None = ging nicht hinaus)
    fn send(&mut self, line: &str) -> Option<u64>;
    /// Antwort auf eine Zeile, falls schon da (Some(ok))
    fn take_ack(&mut self, id: u64) -> Option<bool>;
    fn log(&mut self, s: String);
    /// Befehl für die Oberfläche: hold, pause, resume, start, home, zeroXY, zeroZ
    fn action(&mut self, cmd: &str);
}

/// Was die Anzeige wissen muss (GamepadView)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub pad: Option<PadSnapshot>,
    pub reason: Option<&'static str>,
    pub deadman: bool,
    pub driving: bool,
    pub level: usize,
}

/// Zustand des Takts (gs in gamepad.ts)
pub struct Core {
    pub level: usize,
    prev: Option<Vec<bool>>,
    armed: [bool; 3],
    last_key: String,
    pub driving: bool,
    generation: u64,
    jog_end: [f64; 3],
    queued_until: f64,
    inflight: usize,
    /// geschickte Schritte: Kennung, Fahrt, geschickt um
    pending: Vec<(u64, u64, f64)>,
    edge_seen: HashSet<String>,
    cancel_at: f64,
    cancel_retries: u32,
    last_retry: f64,
    /// Stopp-Zähler beim letzten Takt
    stops: Option<u64>,
    /// war die Lage beim letzten Takt „fahrbar“ (verbunden, kein Alarm, Fenster vorn)?
    was_ok: bool,
}

impl Default for Core {
    fn default() -> Self {
        Core {
            level: jogrules::DEFAULT_LEVEL,
            prev: None,
            armed: [false; 3],
            last_key: String::new(),
            driving: false,
            generation: 0,
            jog_end: [0.0; 3],
            queued_until: 0.0,
            inflight: 0,
            pending: vec![],
            edge_seen: HashSet::new(),
            cancel_at: f64::NEG_INFINITY,
            cancel_retries: 0,
            last_retry: 0.0,
            stops: None,
            was_ok: false,
        }
    }
}

fn ctx_json(c: &Ctx, state: &str) -> Value {
    json!({
        "connected": c.connected, "protocol": c.protocol, "state": state, "jobActive": c.job_active, "jobPaused": c.job_paused,
        "jobLoaded": c.job_loaded, "busy": c.busy, "dialog": c.dialog, "focused": c.focused,
    })
}
/// `parseFloat(settings.get(k))`, nur endlich und > 0 (sonst undefined = Null)
fn setting_pos(m: &MachView, k: &str) -> Value {
    let v = (m.setting)(k).map(|s| crate::importdxf::parse_float(s.trim())).unwrap_or(f64::NAN);
    if v.is_finite() && v > 0.0 {
        json!(v)
    } else {
        Value::Null
    }
}
fn setting_num(m: &MachView, k: &str) -> f64 {
    (m.setting)(k).map(|s| crate::importdxf::parse_float(s.trim())).unwrap_or(f64::NAN)
}
fn jv(a: &[f64]) -> Vec<Value> {
    a.iter().map(|v| if v.is_finite() { json!(v) } else { Value::Null }).collect()
}

impl Core {
    /// stopDrive: tut nichts, wenn gerade nicht gefahren wird
    pub fn stop_drive(&mut self, t: f64, io: &mut dyn PadIo) {
        if !self.driving {
            return;
        }
        self.driving = false;
        self.generation += 1;
        self.inflight = 0;
        self.cancel_at = t;
        self.cancel_retries = 0;
        self.send_cancel(t, io);
    }
    fn send_cancel(&mut self, t: f64, io: &mut dyn PadIo) {
        self.last_retry = t;
        io.realtime(crate::machine::RT_JOG_CANCEL);
    }
    /// stopAndDisarm (Fenster weg, Trennen, Alarm, Stopp)
    pub fn stop_and_disarm(&mut self, t: f64, io: &mut dyn PadIo) {
        self.stop_drive(t, io);
        self.armed = [false; 3];
        self.prev = None;
    }

    /// Andere Verbindung (andere Maschine ausgewählt, neu verbunden): eine Fahrt an der ALTEN abbrechen – `io` gehört noch zu
    /// ihr – und nichts davon mitnehmen: keine Antworten, kein wiederholter Abbruch, Sticks erst wieder nach der Mitte
    pub fn leave(&mut self, t: f64, io: &mut dyn PadIo) {
        self.stop_and_disarm(t, io);
        self.pending.clear();
        (self.inflight, self.cancel_retries, self.stops) = (0, 5, None);
    }

    fn retry_cancel(&mut self, t: f64, connected: bool, state: &str, io: &mut dyn PadIo) {
        if self.driving || self.cancel_retries >= 5 || self.cancel_at < 0.0 || t - self.last_retry < 200.0 {
            return;
        }
        if connected && state == "Jog" {
            self.cancel_retries += 1;
            self.send_cancel(t, io);
        } else if t - self.cancel_at > 1000.0 {
            self.cancel_retries = 5;
        }
    }

    /// Antworten auf geschickte Schritte (das .then von sendAndWait)
    fn acks(&mut self, t: f64, io: &mut dyn PadIo) {
        let mut failed = false;
        let gen = self.generation;
        self.pending.retain(|&(id, g, at)| {
            let a = io.take_ack(id).or_else(|| (t - at > STEP_WAIT_MS).then_some(false));
            match a {
                None => true,
                Some(ok) => {
                    if g == gen {
                        self.inflight = self.inflight.saturating_sub(1);
                        if !ok {
                            failed = true;
                        }
                    }
                    false
                }
            }
        });
        if failed {
            self.stop_drive(t, io);
            self.armed = [false; 3];
            io.log("gp.jogFailed".into());
        }
    }

    /// Ein Takt. `stops` = Stopp-Zähler von mach.rs; `t` in ms
    pub fn tick(&mut self, t: f64, c: &Ctx, pad: Option<&PadSnapshot>, m: &MachView, stops: u64, io: &mut dyn PadIo) -> View {
        let mut c = c.clone();
        // Stand der Oberfläche zu alt: wie „Fenster nicht vorn“
        if c.at.elapsed() > CTX_MAX_AGE {
            c.focused = false;
        }
        // jeder Stopp beendet die Fahrt; Sticks erst wieder nach der Mitte
        if self.stops.is_some_and(|s| s != stops) {
            self.stop_and_disarm(t, io);
        }
        self.stops = Some(stops);
        // Fenster weg, Trennen, Alarm: stopAndDisarm (Ereignisse der App)
        let ok = c.focused && c.connected && m.state != "Alarm";
        if self.was_ok && !ok {
            self.stop_and_disarm(t, io);
        }
        self.was_ok = ok;
        self.acks(t, io);

        let cfg = jogrules::normalize_config(Some(&c.cfg));
        let enabled = cfg["enabled"] == json!(true);
        let level = self.level;
        if !enabled && !c.wanted {
            self.stop_drive(t, io);
            self.prev = None;
            self.retry_cancel(t, c.connected, &m.state, io);
            return View { level, ..Default::default() };
        }
        let ctx = ctx_json(&c, &m.state);
        let reason = jogrules::block_reason(&ctx);
        let Some(pad) = pad else {
            self.stop_drive(t, io);
            self.prev = None;
            self.armed = [false; 3];
            self.retry_cancel(t, c.connected, &m.state, io);
            return View { pad: None, reason, deadman: false, driving: false, level };
        };
        // anderes Gamepad: nichts vom alten Stand übernehmen
        if pad.key != self.last_key {
            self.last_key = pad.key.clone();
            self.stop_drive(t, io);
            self.prev = None;
            self.armed = [false; 3];
        }
        let btn = |i: f64| i >= 0.0 && i.fract() == 0.0 && pad.buttons.get(i as usize).copied().unwrap_or(false);
        let deadman = enabled && btn(cfg["deadman"].as_f64().unwrap_or(-1.0));
        if enabled {
            // Knöpfe nur beim Herunterdrücken; beim ersten Lesen zählt ein schon gedrückter Knopf nicht
            if let Some(prev) = self.prev.clone() {
                for a in ACTIONS {
                    let b = cfg["buttons"][a].as_f64().unwrap_or(-1.0);
                    if b < 0.0 || !btn(b) || prev.get(b as usize).copied().unwrap_or(false) {
                        continue;
                    }
                    if let Some(cmd) = jogrules::resolve_action(a, &ctx, deadman) {
                        self.run(&cmd, t, &cfg, io);
                    }
                }
            }
            // Sticks: Y und Z nach oben = plus (die Schnittstelle meldet oben als -1)
            let held = |k: &str| btn(cfg["buttons"][k].as_f64().unwrap_or(-1.0));
            let z_btn = (if held("zUp") { 1.0 } else { 0.0 }) - (if held("zDown") { 1.0 } else { 0.0 });
            let ax = |i: usize| pad.axes.get(i).map(|v| *v as f64).unwrap_or(0.0);
            let raw = [ax(0), -ax(1), -ax(3)];
            let dz = cfg["deadzone"].as_f64().unwrap_or(0.15);
            let mut values: Vec<f64> = raw.iter().map(|v| jogrules::stick_value(*v, dz)).collect();
            if z_btn != 0.0 {
                values[2] = z_btn;
            }
            let armed_in: Vec<Value> = self.armed.iter().map(|a| json!(a)).collect();
            let a = jogrules::update_armed(&armed_in, &jv(&values), deadman);
            for i in 0..3 {
                self.armed[i] = a.get(i).copied().unwrap_or(false);
            }
            let stick: Vec<f64> = (0..3).map(|i| if self.armed[i] { values[i] } else { 0.0 }).collect();
            // Lage neu: der Knopf eben kann sie geändert haben – hier zählt der Stand dieses Takts
            if jogrules::is_driving(&ctx, deadman, &jv(&stick)) {
                self.drive(&stick, t, &cfg, &c, m, io);
            } else {
                self.stop_drive(t, io);
            }
        } else {
            self.stop_drive(t, io);
        }
        self.retry_cancel(t, c.connected, &m.state, io);
        self.prev = Some(pad.buttons.clone());
        View { pad: Some(pad.clone()), reason, deadman, driving: self.driving, level: self.level }
    }

    fn run(&mut self, cmd: &str, t: f64, cfg: &Value, io: &mut dyn PadIo) {
        match cmd {
            "speedUp" | "speedDown" => {
                let l = if cmd == "speedUp" { (self.level + 1).min(SPEED_LEVELS.len() - 1) } else { self.level.saturating_sub(1) };
                self.level = l;
                let f = SPEED_LEVELS[l];
                let feed = crate::jsmath::js_round(f * cfg["maxFeed"].as_f64().unwrap_or(f64::NAN));
                io.log(format!("gp.speedLog|{}|{}", crate::jsmath::js_num(f * 100.0), crate::jsmath::js_num(feed)));
            }
            "hold" => {
                // stopNow: erst die eigene Fahrt, dann die Oberfläche (Job anhalten, Antasten/Werkzeugwechsel abbrechen …)
                self.stop_drive(t, io);
                self.armed = [false; 3];
                io.action("hold");
            }
            _ => io.action(cmd),
        }
    }

    fn drive(&mut self, stick: &[f64], t: f64, cfg: &Value, c: &Ctx, m: &MachView, io: &mut dyn PadIo) {
        if !self.driving {
            if !jogrules::can_start_drive(&m.state, t, self.cancel_at) {
                return;
            }
            self.driving = true;
            self.jog_end = m.wpos;
            self.queued_until = t;
            self.edge_seen.clear();
            self.cancel_retries = 5;
        }
        let caps: Vec<Value> = ["$110", "$111", "$112"].iter().map(|k| setting_pos(m, k)).collect();
        let vel = jogrules::velocity(&jv(stick), cfg["maxFeed"].as_f64().unwrap_or(2000.0), cfg["maxFeedZ"].as_f64().unwrap_or(500.0), self.level as f64);
        let v = jogrules::limit_to_machine(&vel, &caps);
        let feed = crate::gcodesim::hypot3(v[0], v[1], v[2]);
        let accels: Vec<Value> = (0..3).filter(|&i| v[i] != 0.0 && !v[i].is_nan()).map(|i| setting_pos(m, &format!("$12{i}"))).collect();
        let accel = if accels.iter().all(|a| !a.is_null()) { Some(accels.iter().fold(f64::INFINITY, |a, b| a.min(b.as_f64().unwrap_or(f64::NAN)))) } else { None };
        let ahead = jogrules::lookahead(feed, accel) * 1000.0;
        let step_ms = STEP_S * 1000.0;
        // Verfahrweg und Bett (travelEnv, travel_box, jog_bed) – vor jeder Zeile
        let travel = jv(&[setting_num(m, "$130"), setting_num(m, "$131"), setting_num(m, "$132")]);
        let pulloff = setting_num(m, "$27");
        let env = json!({
            "travel": travel,
            "homeDirMask": crate::gcodesim::to_int32(setting_num(m, "$23")),
            "pulloff": if pulloff.is_finite() { json!(pulloff) } else { Value::Null },
            "homed": c.homed && (crate::gcodesim::to_int32(setting_num(m, "$22")) & 1) == 1,
            "unsure": c.unsure,
            "mpos": jv(&m.mpos), "wpos": jv(&m.wpos),
        });
        let boxes: Vec<Value> = jogrules::travel_box(&env).into_iter().map(|r| r.map(|(a, b)| json!([a, b])).unwrap_or(Value::Null)).collect();
        let (bw, bh) = jogrules::jog_bed(c.bed.0, c.bed.1, &jv(&m.mpos), &jv(&m.wpos), &boxes);
        let vj: Vec<Value> = v.iter().map(|x| json!(x)).collect();
        // höchstens 3 Schritte je Takt
        for _ in 0..3 {
            if !(self.queued_until - t < ahead && self.inflight < MAX_INFLIGHT) {
                break;
            }
            let step = jogrules::plan_hold_step(&vj, &jv(&self.jog_end), bw, bh, &boxes, STEP_S);
            for e in step["edges"].as_array().cloned().unwrap_or_default() {
                let axis = e["axis"].as_u64().unwrap_or(0) as usize;
                let why = e["why"].as_str().unwrap_or("");
                let reached = e["reached"] == json!(true);
                let key = format!("{axis}{why}{reached}");
                if !self.edge_seen.insert(key) {
                    continue;
                }
                let ax = ["X", "Y", "Z"].get(axis).copied().unwrap_or("?");
                if why == "travel" {
                    io.log(format!("hj.travelEdge|{ax}"));
                } else {
                    let b = if axis != 0 { bh } else { bw };
                    io.log(format!("{}|{ax}|{}", if reached { "jog.atEdge" } else { "jog.toEdge" }, crate::jsmath::js_num(b)));
                }
            }
            let line = step["line"].as_str().unwrap_or("").to_string();
            if line.is_empty() {
                return; // am Rand: nichts schicken, Fahrt bleibt „an“, bis der Stick zurückgeht
            }
            let end = step["end"].as_array().cloned().unwrap_or_default();
            for i in 0..3 {
                self.jog_end[i] = end.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
            }
            self.queued_until = self.queued_until.max(t) + step_ms;
            self.inflight += 1;
            match io.send(&line) {
                Some(id) => self.pending.push((id, self.generation, t)),
                None => {
                    self.stop_drive(t, io);
                    self.armed = [false; 3];
                    io.log("gp.jogFailed".into());
                    return;
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Faden

/// Meldung an die Oberfläche
pub enum Out {
    /// Text-Schlüssel, Werte durch | getrennt (gp.speedLog|p|f …)
    Log(String),
    /// Befehl und die Verbindung, die beim Drücken galt: für eine andere Maschine gilt er nicht mehr (gpadwin.rs)
    Action(String, Option<Arc<Watch>>),
}

/// Takt an der echten Verbindung (Machine + Watch)
pub struct LinkIo {
    pub m: Option<crate::machine::Machine>,
    pub w: Arc<Watch>,
    pub out: Sender<Out>,
}

impl PadIo for LinkIo {
    fn realtime(&mut self, b: u8) {
        if let Some(m) = &self.m {
            let _ = m.realtime(b); // Verbindung weg: die Warteschlange läuft von selbst leer
        }
    }
    fn send(&mut self, line: &str) -> Option<u64> {
        let id = self.m.as_ref()?.send_line(line).ok()?;
        Some(id)
    }
    fn take_ack(&mut self, id: u64) -> Option<bool> {
        if id == 0 {
            return Some(true);
        }
        self.w.take_ack(id).map(|a| a.ok)
    }
    fn log(&mut self, s: String) {
        let _ = self.out.send(Out::Log(s));
    }
    fn action(&mut self, cmd: &str) {
        let _ = self.out.send(Out::Action(cmd.into(), self.m.as_ref().map(|_| self.w.clone())));
    }
}

/// Was der Faden mit der Oberfläche teilt
#[derive(Default)]
pub struct Shared {
    pub ctx: Mutex<Option<Ctx>>,
    pub conn: Mutex<Option<PadConn>>,
    pub view: Mutex<View>,
    pub quit: AtomicBool,
}

/// Verbindung des Takts: die Steuerung, was sie meldet, ihr Stopp-Zähler
pub type PadConn = (crate::machine::Machine, Arc<Watch>, Arc<AtomicU64>);

/// Gehört der Takt noch zur selben Verbindung? Wenn nicht: die alte loslassen (leave)
fn follow(core: &mut Core, last: &mut Option<PadConn>, now: &Option<PadConn>, t: f64, out: &Sender<Out>) {
    let same = match (&*last, now) {
        (Some(a), Some(b)) => Arc::ptr_eq(&a.1, &b.1),
        (None, None) => true,
        _ => false,
    };
    if same {
        return;
    }
    let (m, w) = last.take().map_or((None, Arc::new(Watch::default())), |(m, w, _)| (Some(m), w));
    core.leave(t, &mut LinkIo { m, w, out: out.clone() });
    *last = now.clone();
}

/// Faden starten: liest alle 50 ms das Gamepad (gamepad.rs) und fährt
pub fn spawn(sh: Arc<Shared>, out: Sender<Out>, repaint: Box<dyn Fn() + Send>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("gamepad-drive".into())
        .spawn(move || {
            let t0 = Instant::now();
            let mut core = Core::default();
            let mut last_view = View::default();
            let mut last: Option<PadConn> = None;
            while !sh.quit.load(Ordering::Relaxed) {
                let t = t0.elapsed().as_secs_f64() * 1000.0;
                let ctx = sh.ctx.lock().ok().and_then(|c| c.clone()).unwrap_or_default();
                let conn = sh.conn.lock().ok().and_then(|c| c.clone());
                follow(&mut core, &mut last, &conn, t, &out);
                let enabled = jogrules::normalize_config(Some(&ctx.cfg))["enabled"] == json!(true);
                let pad = if enabled || ctx.wanted { crate::gamepad::read() } else { None };
                let (m, w, stops) = match conn {
                    Some((m, w, s)) => (Some(m), w, s.load(Ordering::SeqCst)),
                    None => (None, Arc::new(Watch::default()), 0),
                };
                let snap = w.snap();
                let wr = w.clone();
                let getter = move |k: &str| wr.setting(k);
                let view = MachView { state: snap.state.clone(), mpos: snap.mpos, wpos: snap.wpos, setting: &getter };
                let mut io = LinkIo { m, w: w.clone(), out: out.clone() };
                let v = core.tick(t, &ctx, pad.as_ref(), &view, stops, &mut io);
                if v != last_view {
                    if let Ok(mut s) = sh.view.lock() {
                        *s = v.clone();
                    }
                    last_view = v;
                    repaint();
                }
                std::thread::sleep(Duration::from_millis(TICK_MS));
            }
            // Ende (Programm zu): eine laufende Fahrt noch abbrechen
            if core.driving {
                if let Some((m, ..)) = last {
                    let _ = m.realtime(crate::machine::RT_JOG_CANCEL);
                }
            }
        })
        .expect("gamepad thread")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::mach::Link;
    use crate::machine::RT_STATUS;

    struct TestIo {
        m: crate::machine::Machine,
        w: Arc<Watch>,
        logs: Vec<String>,
        acts: Vec<String>,
    }
    impl PadIo for TestIo {
        fn realtime(&mut self, b: u8) {
            let _ = self.m.realtime(b);
        }
        fn send(&mut self, line: &str) -> Option<u64> {
            self.m.send_line(line).ok()
        }
        fn take_ack(&mut self, id: u64) -> Option<bool> {
            if id == 0 {
                return Some(true);
            }
            self.w.take_ack(id).map(|a| a.ok)
        }
        fn log(&mut self, s: String) {
            self.logs.push(s);
        }
        fn action(&mut self, cmd: &str) {
            self.acts.push(cmd.into());
        }
    }

    /// Andere Maschine ausgewählt, während eine Fahrt läuft: der Abbruch geht an die alte, an die neue nichts
    #[test]
    fn a_drive_is_cancelled_on_the_machine_it_started_on() {
        let (la, a, _) = setup([-200.0, -100.0, -30.0], [0.0; 3]);
        let (lb, b, _) = setup([-200.0, -100.0, -30.0], [0.0; 3]);
        let conn = |l: &Link| Some((l.handle().unwrap(), l.watch.clone(), l.stop_counter()));
        let (tx, _rx) = std::sync::mpsc::channel();
        let (mut core, mut last) = (Core::default(), conn(&la));
        (core.driving, core.armed) = (true, [true; 3]);
        follow(&mut core, &mut last, &conn(&la), 0.0, &tx);
        assert!(core.driving, "same machine: goes on");
        let before = b.lines();
        follow(&mut core, &mut last, &conn(&lb), 50.0, &tx);
        std::thread::sleep(Duration::from_millis(300));
        assert!(a.lines().contains(&"<0x85>".to_string()), "{:?}", a.lines());
        assert_eq!(b.lines(), before);
        assert!(!core.driving && core.armed == [false; 3]);
    }

    fn setup(pos: [f64; 3], wco: [f64; 3]) -> (Link, Board, TestIo) {
        let none: Contact = Box::new(|_| false);
        let (b, rd, wr) = Board::start(pos, wco, none);
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        let h = link.handle().unwrap();
        while link.watch.snap().reports == 0 || link.watch.setting("$130").is_none() {
            let _ = h.realtime(RT_STATUS);
            if link.watch.setting("$130").is_none() && t0.elapsed() > Duration::from_millis(200) {
                let _ = h.send_line("$$");
            }
            assert!(t0.elapsed() < Duration::from_secs(3), "no status");
            std::thread::sleep(Duration::from_millis(30));
        }
        let io = TestIo { m: h, w: link.watch.clone(), logs: vec![], acts: vec![] };
        (link, b, io)
    }
    fn ctx(enabled: bool) -> Ctx {
        let mut cfg = jogrules::default_config();
        cfg["enabled"] = json!(enabled);
        Ctx { cfg, connected: true, protocol: "grbl".into(), focused: true, bed: (300.0, 200.0), homed: true, at: Instant::now(), ..Default::default() }
    }
    fn pad(buttons: &[usize], axes: [f32; 4]) -> PadSnapshot {
        let mut b = vec![false; 17];
        for &i in buttons {
            b[i] = true;
        }
        PadSnapshot { key: "rust:0".into(), id: "Test".into(), standard: true, buttons: b, axes: axes.to_vec() }
    }
    fn view_of(w: &Watch) -> (String, [f64; 3], [f64; 3]) {
        let s = w.snap();
        (s.state, s.mpos, s.wpos)
    }
    /// Takt mit frischem Stand der Oberfläche (sonst gilt ein langer Test als „Fenster nicht vorn“)
    fn tick(core: &mut Core, t: f64, c: &Ctx, p: Option<&PadSnapshot>, link: &Link, io: &mut TestIo) -> View {
        let c = Ctx { at: Instant::now(), ..c.clone() };
        tick_raw(core, t, &c, p, link, io)
    }
    fn tick_raw(core: &mut Core, t: f64, c: &Ctx, p: Option<&PadSnapshot>, link: &Link, io: &mut TestIo) -> View {
        // frischer Statusbericht wie das Abfragen der App
        let _ = io.m.realtime(RT_STATUS);
        std::thread::sleep(Duration::from_millis(25));
        let (state, mpos, wpos) = view_of(&link.watch);
        let w = link.watch.clone();
        let g = move |k: &str| w.setting(k);
        let m = MachView { state, mpos, wpos, setting: &g };
        core.tick(t, c, p, &m, link.stops(), io)
    }
    fn jogs(b: &Board) -> Vec<String> {
        b.lines().into_iter().filter(|l| l.starts_with("$J=") || l.starts_with('<')).collect()
    }

    /// Totmann gehalten + Stick nach rechts: Schritte genau wie plan_hold_step; Loslassen: sofort 0x85, keine weitere Zeile
    #[test]
    fn deadman_held_drives_and_release_cancels_at_once() {
        let (link, b, mut io) = setup([-200.0, -150.0, -10.0], [-250.0, -180.0, -20.0]);
        let mut core = Core::default();
        let c = ctx(true);
        let lb = 4; // Totmann ab Werk
        let mut t = 1000.0;
        // erstes Lesen: Stick ausgeschlagen ohne Totmann → nichts (und nicht scharf)
        tick(&mut core, t, &c, Some(&pad(&[], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        // Totmann, Stick noch ausgeschlagen: erst zurück in die Mitte
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[lb], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(!core.driving && jogs(&b).is_empty(), "{:?}", b.lines());
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[lb], [0.0, 0.0, 0.0, 0.0])), &link, &mut io);
        // jetzt voll nach rechts: Stufe 1 (25 %) von 2000 = 500 mm/min, 0,1 s → X0.833
        t += 50.0;
        let v = tick(&mut core, t, &c, Some(&pad(&[lb], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(v.driving && v.deadman);
        let first = jogrules::plan_hold_step(&[json!(500.0), json!(0.0), json!(0.0)], &[json!(50.0), json!(30.0), json!(10.0)], 0.0, 0.0, &[Value::Null, Value::Null, Value::Null], STEP_S);
        // Verfahrweg-Kasten (referenziert, $130=300 …) ist weit weg: der Schritt ist der ungekürzte
        assert_eq!(first["line"], json!("$J=G21 G91 X0.833 F500"));
        std::thread::sleep(Duration::from_millis(80));
        let sent = jogs(&b);
        assert!(!sent.is_empty() && sent.iter().all(|l| l == "$J=G21 G91 X0.833 F500"), "{sent:?}");
        assert!(sent.len() <= 3, "höchstens 3 je Takt: {sent:?}");
        // Totmann los: sofort 0x85, danach keine Zeile mehr
        t += 50.0;
        let v = tick(&mut core, t, &c, Some(&pad(&[], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(!v.driving);
        std::thread::sleep(Duration::from_millis(40));
        let n = b.lines().len();
        assert_eq!(b.lines().last().map(String::as_str), Some("<0x85>"), "{:?}", b.lines());
        for _ in 0..5 {
            t += 50.0;
            tick(&mut core, t, &c, Some(&pad(&[], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(b.lines()[n..].iter().all(|l| !l.starts_with("$J=")), "{:?}", b.lines());
        // wieder Totmann mit ausgeschlagenem Stick: entwaffnet, fährt nicht
        t += 300.0;
        tick(&mut core, t, &c, Some(&pad(&[lb], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(!core.driving);
    }

    /// Stopp (Stopp-Zähler) mitten in der Fahrt: 0x85, entwaffnet, keine Zeile mehr, bis der Stick in der Mitte war
    #[test]
    fn a_stop_ends_the_drive_and_disarms() {
        let (link, b, mut io) = setup([-200.0, -150.0, -10.0], [-250.0, -180.0, -20.0]);
        let mut core = Core::default();
        let c = ctx(true);
        let mut t = 1000.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0; 4])), &link, &mut io);
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0, -1.0, 0.0, 0.0])), &link, &mut io);
        assert!(core.driving);
        link.stop().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let n = b.lines().len();
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0, -1.0, 0.0, 0.0])), &link, &mut io);
        assert!(!core.driving);
        for _ in 0..6 {
            t += 200.0;
            tick(&mut core, t, &c, Some(&pad(&[4], [0.0, -1.0, 0.0, 0.0])), &link, &mut io);
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(b.lines()[n..].iter().all(|l| !l.starts_with("$J=")), "{:?}", b.lines());
        assert!(b.lines()[n..].iter().any(|l| l == "<0x85>"), "{:?}", b.lines());
    }

    /// Stand der Oberfläche zu alt (Oberfläche hängt) oder Fenster nicht vorn: Fahrt hält an
    #[test]
    fn stale_ui_or_lost_focus_stops() {
        let (link, b, mut io) = setup([-200.0, -150.0, -10.0], [-250.0, -180.0, -20.0]);
        let mut core = Core::default();
        let mut c = ctx(true);
        let mut t = 1000.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0; 4])), &link, &mut io);
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(core.driving);
        c.at = Instant::now() - Duration::from_millis(400);
        t += 50.0;
        let v = tick_raw(&mut core, t, &c, Some(&pad(&[4], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(!core.driving && v.reason == Some("focus"));
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(b.lines().last().map(String::as_str), Some("<0x85>"));
        // Gamepad weg: auch Stopp
        let mut c = ctx(true);
        t += 300.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0; 4])), &link, &mut io);
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(core.driving);
        t += 50.0;
        tick(&mut core, t, &c, None, &link, &mut io);
        assert!(!core.driving);
        // Job läuft: nie fahren
        c.job_active = true;
        t += 300.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0; 4])), &link, &mut io);
        t += 50.0;
        let v = tick(&mut core, t, &c, Some(&pad(&[4], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        assert!(!core.driving && v.reason == Some("job"));
    }

    /// Knöpfe: Stopp immer (auch ohne Totmann), Start nur als Rückfrage, Nullpunkt/Referenz nur mit Totmann
    #[test]
    fn buttons_like_the_app() {
        let (link, _b, mut io) = setup([-200.0, -150.0, -10.0], [-250.0, -180.0, -20.0]);
        let mut core = Core::default();
        let mut c = ctx(true);
        c.job_loaded = true;
        let mut t = 1000.0;
        tick(&mut core, t, &c, Some(&pad(&[], [0.0; 4])), &link, &mut io);
        for b in [1, 2, 3, 0, 9] {
            t += 50.0;
            tick(&mut core, t, &c, Some(&pad(&[b], [0.0; 4])), &link, &mut io);
            t += 50.0;
            tick(&mut core, t, &c, Some(&pad(&[], [0.0; 4])), &link, &mut io);
        }
        assert_eq!(io.acts, vec!["hold"]);
        for b in [2, 3, 0, 9, 12] {
            t += 50.0;
            tick(&mut core, t, &c, Some(&pad(&[4, b], [0.0; 4])), &link, &mut io);
            t += 50.0;
            tick(&mut core, t, &c, Some(&pad(&[4], [0.0; 4])), &link, &mut io);
        }
        assert_eq!(io.acts, vec!["hold", "zeroXY", "home", "zeroZ", "start"]);
        assert_eq!(core.level, 2);
        assert_eq!(io.logs, vec!["gp.speedLog|50|1000"]);
    }

    /// Bettrand: Schritt gekürzt, Meldung einmal; Verfahrweg ebenso (travel_box)
    #[test]
    fn steps_are_clamped_before_sending() {
        // Maschinen- = Werkstück-Lage: Bett zählt (300 × 200); X steht bei 299,9
        let (link, b, mut io) = setup([299.9, 100.0, 0.0], [0.0, 0.0, 0.0]);
        let mut core = Core::default();
        let mut c = ctx(true);
        c.homed = false;
        let mut t = 1000.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [0.0; 4])), &link, &mut io);
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[4], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
        std::thread::sleep(Duration::from_millis(60));
        let sent = jogs(&b);
        assert_eq!(sent.first().map(String::as_str), Some("$J=G21 G91 X0.100 F60"), "{sent:?}");
        assert!(sent.len() == 1, "{sent:?}");
        assert!(io.logs.iter().any(|l| l.starts_with("jog.toEdge|X")), "{:?}", io.logs);
        t += 50.0;
        tick(&mut core, t, &c, Some(&pad(&[], [1.0, 0.0, 0.0, 0.0])), &link, &mut io);
    }

    #[test]
    fn gamepad_texts_exist_in_every_language() {
        for (lang, _) in crate::texts::LANGS {
            let tx = crate::texts::Texts::new(lang);
            let mut keys: Vec<String> = ["gp.title", "gp.intro", "gp.enable", "gp.nonStandard", "gp.moveHead", "gp.deadman", "gp.deadmanTip", "gp.maxFeed",
                "gp.maxFeedTip", "gp.maxFeedZ", "gp.maxFeedZTip", "gp.deadzone", "gp.deadzoneTip", "gp.buttonsHead", "gp.safety", "gp.speed", "gp.speedLog",
                "gp.jogFailed", "gp.startTitle", "gp.startText", "gp.startGone", "gp.st.noPad", "gp.st.off", "gp.st.ready", "gp.st.driving",
                "hj.travelEdge", "jog.atEdge", "jog.toEdge", "lathe.noMove", "dlg.cancel", "rp.start"]
                .iter().map(|s| s.to_string()).collect();
            keys.extend(ACTIONS.iter().map(|a| format!("gp.act.{a}")));
            keys.extend(["notConnected", "protocol", "alarm", "job", "busy", "dialog", "focus", "state"].iter().map(|w| format!("gp.why.{w}")));
            for k in keys {
                assert!(tx.has(&k), "{lang}: {k}");
            }
        }
    }
}
