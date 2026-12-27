//! ANTASTEN UND NULLPUNKTE IM PROBESTÜCK – die Abläufe, die die Maschine fahren, im eigenen Faden.
//!
//! Gleiche Zeilen in gleicher Reihenfolge wie die App: Grundbausteine und Wächter aus src-ui/pseq.rs, Tasterplatte und
//! Werkzeuglängensensor aus src-ui/probeh.rs, X/Y antasten über core/src/xyprobe.rs (hier unverändert eingebunden,
//! `Io` für die echte Verbindung wie `Machine` in pseq.rs) mit dem Ablauf aus src-ui/xyph.rs, Kamera-Nullpunkt aus
//! src-ui/camzerow.rs (Fahrt-Plan nur aus cameraoffset.rs), Nullfahrt aus src-ui/connw.rs (zerohome.rs),
//! Koordinatensystem aus src-ui/wcssync.rs. Gewartet wird hier blockierend statt mit Promises.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – nichts davon ist an einer echten Maschine ausprobiert:
//!  - Ein gestoppter Ablauf bleibt gestoppt: jeder Stopp, Reset, jedes Trennen zählt den Stopp-Zähler von mach.rs hoch;
//!    ein Ablauf vergleicht ihn vor jeder Zeile mit dem Stand beim Anfang und schickt danach nichts mehr.
//!  - Stopp beim Antasten: mach.rs hält an (Halt + Jog-Abbruch) und setzt erst danach zurück.
//!  - Der Wächter (wie pseq_report) prüft jeden Statusbericht: Kontakt, aber die Maschine fährt weiter, oder Z fährt beim
//!    Antasten nach oben → sofort Halt, dann Reset.
//!  - Z fährt nur beim Antasten selbst nach unten (wie die App); alle anderen Fahrten heben Z oder bleiben in X/Y.
//!  - Vor dem Fahren wird der Weg gegen die Maschinengrenzen ($130–$132, softlimits.rs) geprüft.
use crate::protos::Conn;
use crate::jsmath::{js_num, js_round, to_fixed};
use crate::machine::{Machine, RT_HOLD, RT_JOG_CANCEL, RT_RESET, RT_STATUS};
use crate::texts::Texts;
use crate::xyprobe::{self, Corner, Fail, Io, XYOpts, XYState};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Hochfahren höchstens so weit (LIFT_MAX in src/probe.ts)
pub const LIFT_MAX: f64 = 30.0;

/// Antwort auf eine Zeile (Ack in machine.ts): -1 nicht gesendet, -2 verworfen (Reset/Neustart/Stopp), -3 Zeit um
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ack {
    pub ok: bool,
    pub code: i64,
}

/// Wächter-Zustand (guard in src/probe.ts)
#[derive(Clone, Debug, Default)]
pub struct Guard {
    pub on: bool,
    /// gerade läuft die Suche nach unten (dann darf Z nicht steigen)
    pub probing: bool,
    /// gerade weg vom Kontakt hochfahren (Taster darf da noch geschlossen sein)
    pub away: bool,
    /// X/Y antasten: reagiert selbst auf jeden Kontakt
    pub own: bool,
    pub z0: f64,
    pub hits: u32,
    /// "" oder "noStop" / "wrongDir"
    pub tripped: &'static str,
}

/// zuletzt gemeldeter Stand der Steuerung
#[derive(Clone, Debug)]
pub struct Snap {
    /// Kopf des Zustands ("Idle", "Jog", "Hold" …) wie machine.status.state in der App
    pub state: String,
    pub mpos: [f64; 3],
    pub wpos: [f64; 3],
    /// ausgelöste Eingänge (Pn:…)
    pub pins: String,
    pub spindle: f64,
    pub acc: Option<String>,
    /// Zahl der Statusberichte bisher (frischer Bericht = Zahl ist gestiegen)
    pub reports: u64,
    pub alive: bool,
    /// Achsen A–C (Maschine und Werkstück), leer bei drei Achsen
    pub ext_mpos: Vec<f64>,
    pub ext_wpos: Vec<f64>,
}

impl Default for Snap {
    fn default() -> Self {
        Snap { state: String::new(), mpos: [f64::NAN; 3], wpos: [f64::NAN; 3], pins: String::new(), spindle: f64::NAN, acc: None, reports: 0, alive: true, ext_mpos: vec![], ext_wpos: vec![] }
    }
}

#[derive(Default)]
struct Inner {
    snap: Snap,
    acks: HashMap<u64, Ack>,
    /// zählt Neustarts der Steuerung (Willkommensmeldung): offene Antworten kommen danach nie (flushAcks)
    flushes: u64,
    /// aktives System laut $G ("" = unbekannt) und vom Nutzer gewähltes ("" = nie gewählt)
    wcs: String,
    wcs_wanted: String,
    /// die nächste [GC:…]-Zeile nicht in die Konsole (muteNextParserReply)
    mute_gc: bool,
    /// zuletzt gemeldeter Programm-Zustand ([GC:…] ohne Klammer) und wie viele bisher kamen (Werkzeugwechsel, tcio.rs)
    gc: String,
    gcs: u64,
    /// Nummer der Referenzfahrt-Zeile ($H, $HX …), auf die noch keine Antwort kam: so lange fährt die Maschine
    homing: Option<u64>,
    /// letzte Fahrzeile eines Ablaufs (`Pio`): der Statusbericht zeigt sie erst etwas später (Stopp in mach.rs)
    moved: Option<Instant>,
    /// Einstellungen ($n=…), wie gemeldet – der Werkzeugwechsel liest $22/$23/$27 im eigenen Faden
    settings: HashMap<String, String>,
    /// Text-Antworten mitschreiben (WLAN-Seite fragt $I/[ESP…] still, wie `ask` in src-ui/wifih.rs); None = aus
    tap: Option<Vec<String>>,
    guard: Guard,
    /// für den Wächter: Halt und Reset schicken. Nur lose: die Verbindung trägt diesen Wächter in ihren Meldungen,
    /// ein festes `Machine` hier hielte sie für immer am Leben (Port nach dem Trennen belegt bis zum Programmende)
    m: Option<crate::machine::MachineRef>,
}

/// so viele Zeilen sammelt `tap` höchstens (grblHAL $ES/$ESG: einige hundert Einstellungen mit Beschreibungen)
const TAP_MAX: usize = 8000;

/// Was die Abläufe aus den Meldungen der Steuerung brauchen – gefüllt im Lese-Faden der Verbindung (Emitter in mach.rs)
#[derive(Default)]
pub struct Watch {
    inner: Mutex<Inner>,
    cv: Condvar,
}

fn xyz(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

impl Watch {
    pub fn attach(&self, m: Machine) {
        if let Ok(mut i) = self.inner.lock() {
            i.m = Some(m.downgrade());
        }
    }

    pub fn snap(&self) -> Snap {
        self.inner.lock().map(|i| i.snap.clone()).unwrap_or_default()
    }
    pub fn guard(&self) -> Guard {
        self.inner.lock().map(|i| i.guard.clone()).unwrap_or_default()
    }
    pub(crate) fn with_guard(&self, f: impl FnOnce(&mut Guard)) {
        if let Ok(mut i) = self.inner.lock() {
            f(&mut i.guard);
        }
    }
    pub fn wcs(&self) -> (String, String) {
        self.inner.lock().map(|i| (i.wcs.clone(), i.wcs_wanted.clone())).unwrap_or_default()
    }
    fn set_wanted(&self, w: &str) {
        if let Ok(mut i) = self.inner.lock() {
            i.wcs_wanted = w.to_string();
        }
    }
    fn mute_gc(&self, on: bool) {
        if let Ok(mut i) = self.inner.lock() {
            i.mute_gc = on;
        }
    }
    /// ein Ablauf schickt gleich eine Fahrzeile
    fn note_moved(&self) {
        if let Ok(mut i) = self.inner.lock() {
            i.moved = Some(Instant::now());
        }
    }
    /// wann ein Ablauf zuletzt eine Fahrzeile geschickt hat
    pub fn moved(&self) -> Option<Instant> {
        self.inner.lock().ok().and_then(|i| i.moved)
    }
    /// eine Einstellung der Steuerung, wie zuletzt gemeldet
    pub fn setting(&self, k: &str) -> Option<String> {
        self.inner.lock().ok().and_then(|i| i.settings.get(k).cloned())
    }
    /// Antwort auf eine geschickte Zeile abholen, falls schon da (Gamepad-Takt, gpadio.rs)
    pub fn take_ack(&self, id: u64) -> Option<Ack> {
        self.inner.lock().ok().and_then(|mut i| i.acks.remove(&id))
    }

    /// Text-Antworten ab jetzt mitschreiben (true) bzw. abholen und aufhören (false)
    pub fn tap(&self, on: bool) -> Vec<String> {
        let Ok(mut i) = self.inner.lock() else { return vec![] };
        let got = i.tap.take().unwrap_or_default();
        if on {
            i.tap = Some(vec![]);
        }
        got
    }
    /// so oft hat die Steuerung neu gestartet (Willkommensmeldung)
    pub fn flushes(&self) -> u64 {
        self.inner.lock().map(|i| i.flushes).unwrap_or(0)
    }
    /// zuletzt gemeldeter Programm-Zustand ($G) und Zahl der Meldungen bisher
    pub fn last_gc(&self) -> (u64, String) {
        self.inner.lock().map(|i| (i.gcs, i.gc.clone())).unwrap_or_default()
    }
    /// eine [GC:…]-Zeile kam: soll sie still bleiben? (einmal)
    pub fn take_gc_mute(&self) -> bool {
        self.inner.lock().map(|mut i| std::mem::take(&mut i.mute_gc)).unwrap_or(false)
    }
    /// Handzeile (Konsole, Knöpfe): wählt sie ein System, gilt das als gewählt und das aktive als unbekannt; M2/M30 setzt zurück
    pub fn note_manual_line(&self, line: &str) {
        let w = crate::rules::wcs_in_line(line);
        if let Ok(mut i) = self.inner.lock() {
            if !w.is_empty() {
                i.wcs_wanted = w;
                i.wcs.clear();
            } else if crate::rules::line_resets_wcs(line) {
                i.wcs.clear();
            }
        }
    }

    /// eine Zeile ging hinaus: ist es eine Referenzfahrt, läuft sie, bis die Antwort mit dieser Nummer kommt.
    /// Klassisches GRBL meldet währenddessen gar keinen Zustand (der letzte, „Idle“, bleibt stehen)
    pub fn note_home_line(&self, line: &str, id: u64) {
        if id == 0 || !is_home_line(line) {
            return;
        }
        if let Ok(mut i) = self.inner.lock() {
            // die Antwort war schneller (z. B. error:5, Referenzfahrt aus)
            if !i.acks.contains_key(&id) {
                i.homing = Some(id);
            }
        }
    }
    /// Referenzfahrt unterwegs: von uns geschickt und noch ohne Antwort, oder von der Steuerung gemeldet (FluidNC, grblHAL)
    pub fn homing(&self) -> bool {
        self.inner.lock().map(|i| i.homing.is_some() || i.snap.state == "Home").unwrap_or(false)
    }

    /// jede Meldung der Steuerung (im Lese-Faden)
    pub fn on_event(&self, name: &str, v: &Value) {
        let Ok(mut i) = self.inner.lock() else { return };
        match name {
            "machine-status" => {
                i.snap.state = v["state"].as_str().unwrap_or("").to_string();
                if let Some(m) = xyz(&v["mpos"]) {
                    i.snap.mpos = m;
                }
                if let Some(w) = xyz(&v["wpos"]) {
                    i.snap.wpos = w;
                }
                i.snap.pins = v["pins"].as_str().unwrap_or("").to_string();
                i.snap.spindle = v["spindle"].as_f64().unwrap_or(f64::NAN);
                i.snap.acc = v["acc"].as_str().map(str::to_string);
                let list = |k: &str| v["ext"][k].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
                (i.snap.ext_mpos, i.snap.ext_wpos) = (list("mpos"), list("wpos"));
                i.snap.reports += 1;
                guard_report(&mut i);
            }
            "machine-line" => {
                let id = v["id"].as_u64();
                if id.is_some() && id == i.homing && matches!(v["kind"].as_str(), Some("ok" | "error" | "timeout")) {
                    i.homing = None;
                }
                match (v["kind"].as_str(), id) {
                    (Some("ok"), Some(id)) => remember(&mut i.acks, id, Ack { ok: true, code: 0 }),
                    (Some("error"), Some(id)) => remember(&mut i.acks, id, Ack { ok: false, code: v["code"].as_i64().unwrap_or(0) }),
                    (Some("timeout"), Some(id)) => remember(&mut i.acks, id, Ack { ok: false, code: -3 }),
                    (Some("setting"), _) => {
                        if let (Some(k), Some(val)) = (v["key"].as_str(), v["value"].as_str()) {
                            if let Some(t) = i.tap.as_mut().filter(|t| t.len() < TAP_MAX) {
                                t.push(format!("{k}={val}"));
                            }
                            if i.settings.len() < 1000 || i.settings.contains_key(k) {
                                i.settings.insert(k.chars().take(16).collect(), val.chars().take(200).collect());
                            }
                        }
                    }
                    (Some("msg" | "text"), _) => {
                        let text = v["text"].as_str().unwrap_or("");
                        if let Some(t) = i.tap.as_mut().filter(|t| t.len() < TAP_MAX) {
                            t.push(text.trim().chars().take(400).collect());
                        }
                        if let Some(g) = text.strip_prefix("[GC:").and_then(|t| t.strip_suffix(']')) {
                            i.gc = g.chars().take(200).collect();
                            i.gcs += 1;
                        }
                        let w = crate::rules::parse_active_wcs(text);
                        if !w.is_empty() {
                            i.wcs = w.to_string();
                        }
                    }
                    _ => {}
                }
            }
            "machine-welcome" => {
                // nach einem Reset steht GRBL wieder auf G54; offene Antworten kommen nicht mehr
                i.wcs.clear();
                i.flushes += 1;
                i.homing = None;
            }
            "machine-alarm" => i.homing = None,
            "machine-job-done" => i.wcs.clear(),
            "machine-disconnected" => {
                i.snap.alive = false;
                i.homing = None;
            }
            _ => {}
        }
        drop(i);
        self.cv.notify_all();
    }

    /// warten, bis sich etwas tut (höchstens `ms`)
    fn wait(&self, ms: u64) {
        if let Ok(g) = self.inner.lock() {
            let _ = self.cv.wait_timeout(g, Duration::from_millis(ms.max(1)));
        }
    }
}

/// `$H` oder eine Achse allein (`$HX`, `$HXY`) – nicht `$Hostname=…`
pub fn is_home_line(line: &str) -> bool {
    let l = line.trim().to_ascii_uppercase();
    l.strip_prefix("$H").is_some_and(|r| r.trim().chars().all(|c| "XYZABCUVW".contains(c)))
}

/// Antworten merken; alte (z. B. von Konsolen-Zeilen, die niemand abholt) verwerfen
fn remember(acks: &mut HashMap<u64, Ack>, id: u64, a: Ack) {
    acks.insert(id, a);
    if acks.len() > 512 {
        let keep = id.saturating_sub(256);
        acks.retain(|k, _| *k >= keep);
    }
}

/// Wächter bei jedem neuen Statusbericht (pseq_report)
fn guard_report(i: &mut Inner) {
    let g = &mut i.guard;
    if !g.on || !g.tripped.is_empty() {
        return;
    }
    let c = i.snap.pins.contains('P');
    // weg vom Kontakt: sobald der Taster frei ist, wieder scharf
    if g.away && !c {
        g.away = false;
    }
    let moving = matches!(i.snap.state.as_str(), "Run" | "Jog" | "Home");
    // Kontakt, aber die Maschine fährt weiter – erst nach 2 Berichten eingreifen
    let mut why = "";
    if c && moving && !g.away && !g.probing && !g.own {
        g.hits += 1;
        if g.hits >= 2 {
            why = "noStop";
        }
    } else {
        g.hits = 0;
    }
    if g.probing && moving && i.snap.mpos[2] > g.z0 + 0.5 {
        why = "wrongDir";
    }
    if why.is_empty() {
        return;
    }
    g.tripped = why;
    // Halt sofort, Reset erst, wenn der Halt raus ist
    if let Some(m) = i.m.as_ref().and_then(|m| m.get()) {
        std::thread::spawn(move || {
            if m.realtime(RT_HOLD).is_ok() {
                let _ = m.realtime(RT_RESET);
            }
        });
    }
}

/// Zahl wie JavaScript sie schreibt (String(n))
fn jn(v: f64) -> String {
    js_num(v)
}
/// `v.toFixed(d)`
fn fx(v: f64, d: usize) -> String {
    to_fixed(v, d)
}

/// Einstellungen des Antastens (cnc_craft_probe, src/probe.ts): alle Schlüssel mit Standard, Zahlen wie `Number(x)`
pub const PROBE_KEY: &str = "cnc_craft_probe";
pub const PROBE_DEF: [(&str, f64); 31] = [
    ("plate", 20.0), ("sx", 0.0), ("sy", 0.0), ("sensorH", 30.0), ("material", 10.0), ("travel", 50.0), ("fast", 200.0), ("slow", 25.0),
    ("lift", 10.0), ("sensorSet", 0.0), ("mx", 100.0), ("my", 100.0), ("mnx", 5.0), ("mny", 5.0), ("hop", 3.0), ("mzero", 1.0),
    ("tcMode", 0.0), ("tcSafe", -2.0), ("tcLift", 0.0), ("tcWorkZ", 40.0), ("tcSz", -2.0), ("tcTravel", 80.0), ("tcPos", 0.0), ("tcX", 0.0),
    ("tcY", 0.0), ("tcFeed", 1500.0), ("tcM6", 0.0), ("drOn", 0.0), ("drMin", 60.0),
    // Höhenkarte: auffällige Punkte noch einmal messen, runde Fläche
    ("mcheck", 1.0), ("msmooth", 1.0),
];

#[derive(Clone, Debug, PartialEq)]
pub struct ProbeSet {
    pub v: Vec<(String, f64)>,
    /// Höhenkarte: Höhe über dem Blech, bei der der Taster auslöst (Schalter-Versatz am Brennerhalter); nicht gespeichert
    pub zero: f64,
    /// Höhenkarte mit dem Plasmabrenner; nicht gespeichert
    pub plasma: bool,
}

impl ProbeSet {
    /// Z am ersten Punkt der Höhenkarte. G21: nach einem Programm in Zoll (G20) zählte die Zahl sonst als Zoll
    pub fn zero_line(&self) -> String {
        format!("{}G10 L20 P0 Z{}", if self.zero == 0.0 { "" } else { "G21 " }, js_num(self.zero))
    }
    /// load() in src/probe.ts: nur bekannte Schlüssel, endliche Zahlen; lift 0 … 30
    pub fn load(raw: Option<&Value>) -> Self {
        let mut v: Vec<(String, f64)> = PROBE_DEF.iter().map(|(k, d)| (k.to_string(), *d)).collect();
        if let Some(Value::Object(o)) = raw {
            for (k, x) in v.iter_mut() {
                if let Some(s) = o.get(k.as_str()) {
                    let n = crate::twosided::js_to_number(Some(s));
                    if n.is_finite() {
                        *x = n;
                    }
                }
            }
        }
        let mut s = ProbeSet { v, zero: 0.0, plasma: false };
        let l = s.get("lift");
        s.set("lift", l.clamp(0.0, LIFT_MAX));
        s
    }
    pub fn get(&self, k: &str) -> f64 {
        self.v.iter().find(|(n, _)| n == k).map_or(f64::NAN, |(_, x)| *x)
    }
    pub fn set(&mut self, k: &str, x: f64) {
        if let Some(e) = self.v.iter_mut().find(|(n, _)| n == k) {
            e.1 = x;
        }
    }
    /// JSON.stringify(probeSettings)
    pub fn to_json(&self) -> String {
        let mut m = Map::new();
        for (k, x) in &self.v {
            m.insert(k.clone(), json!(x));
        }
        Value::Object(m).to_string()
    }
    /// lift_mm (pseq.rs): höchstens LIFT_MAX
    fn lift_mm(&self) -> f64 {
        self.get("lift").max(0.0).min(LIFT_MAX)
    }
}

// ------------------------------------------------------------------ Verbindung für einen Ablauf

/// Ein Ablauf im eigenen Faden: Verbindung, Mitlesen, Stopp-Zähler, Protokoll
pub struct Pio {
    /// meist GRBL; Makros laufen wie in der App auch mit Marlin, Ruida und K40
    pub m: Conn,
    pub w: Arc<Watch>,
    stops: Arc<AtomicU64>,
    s0: u64,
    log_fn: Box<dyn Fn(String) + Send>,
    pub tx: Texts,
    t0: Instant,
}

impl Pio {
    pub fn new(m: impl Into<Conn>, w: Arc<Watch>, stops: Arc<AtomicU64>, tx: Texts, log: Box<dyn Fn(String) + Send>) -> Self {
        let s0 = stops.load(Ordering::SeqCst);
        Pio { m: m.into(), w, stops, s0, log_fn: log, tx, t0: Instant::now() }
    }
    /// seit dem Anfang gestoppt, zurückgesetzt oder getrennt?
    pub fn stopped(&self) -> bool {
        self.stops.load(Ordering::SeqCst) != self.s0
    }
    pub fn log(&self, s: String) {
        (self.log_fn)(s)
    }
    fn t(&self, k: &str) -> String {
        self.tx.t(k)
    }
    fn tv(&self, k: &str, vars: &[(&str, String)]) -> String {
        self.tx.tv(k, vars)
    }
    pub fn snap(&self) -> Snap {
        self.w.snap()
    }
    pub fn state(&self) -> String {
        self.w.snap().state
    }
    pub fn connected(&self) -> bool {
        self.m.is_alive() && self.w.snap().alive
    }
    fn contact(&self) -> bool {
        self.w.snap().pins.contains('P')
    }
    fn mpos(&self, i: usize) -> f64 {
        self.w.snap().mpos[i]
    }
    fn tripped(&self) -> bool {
        !self.w.guard().tripped.is_empty()
    }
    pub fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64() * 1000.0
    }
    pub fn realtime(&self, b: u8) -> Result<(), String> {
        self.m.realtime(b)
    }
    /// schlafen; ein Stopp weckt früher (danach schickt der Ablauf ohnehin nichts mehr)
    pub fn sleep(&self, ms: f64) {
        let end = Instant::now() + Duration::from_millis(ms.max(0.0) as u64);
        while Instant::now() < end && !self.stopped() {
            std::thread::sleep(Duration::from_millis(5).min(end.saturating_duration_since(Instant::now())));
        }
    }

    /// sendAndWait (machine.ts): Zeile schicken, auf "ok"/"error" mit derselben Nummer warten
    pub fn send_and_wait(&self, line: &str, timeout_ms: f64, quiet: bool) -> Ack {
        if !quiet {
            self.log(format!("> {}", crate::mach::mask_typed(line)));
        }
        let flush0 = self.w.inner.lock().map(|i| i.flushes).unwrap_or(0);
        if crate::mach::moving_line(line) {
            self.w.note_moved();
        }
        // Kommt der Stopp genau jetzt, geht die Zeile nicht mehr hinaus. Aufräum-Zeilen nach einem Stopp sind erlaubt
        let sent = if self.stopped() { self.m.send_line(line) } else { self.m.send_line_unless(line, &|| self.stopped()) };
        let id = match sent {
            Ok(id) => id,
            Err(_) => return Ack { ok: false, code: -1 },
        };
        if id == 0 {
            return Ack { ok: true, code: 0 };
        }
        self.w.note_home_line(line, id);
        let end = Instant::now() + Duration::from_millis(timeout_ms.max(0.0) as u64);
        loop {
            if let Ok(mut i) = self.w.inner.lock() {
                if let Some(a) = i.acks.remove(&id) {
                    return a;
                }
                // Neustart der Steuerung: die Antwort kommt nie (flushAcks(false))
                if i.flushes != flush0 {
                    return Ack { ok: false, code: -2 };
                }
            }
            // Stopp/Reset (machine.ts: realtime(reset) → flushAcks) oder Verbindung weg
            if self.stopped() || !self.connected() {
                return Ack { ok: false, code: -2 };
            }
            if Instant::now() >= end {
                return Ack { ok: false, code: -3 };
            }
            self.w.wait(10);
        }
    }

    /// `a.code && a.code > 0 ? errorText(a.code) : String(a.code ?? "")`
    fn err_of(&self, a: &Ack) -> String {
        if a.code > 0 {
            let k = format!("grbl.err.{}", a.code);
            return if self.tx.has_key(&k) { self.t(&k) } else { self.t("grbl.errUnknown") };
        }
        a.code.to_string()
    }

    /// frischen Statusbericht abwarten (nach „?“), höchstens 400 ms
    pub fn fresh_status(&self) {
        let n = self.w.snap().reports;
        if self.realtime(RT_STATUS).is_err() {
            return;
        }
        let end = Instant::now() + Duration::from_millis(400);
        while self.w.snap().reports == n && Instant::now() < end {
            self.w.wait(10);
        }
    }

    /// Warten, bis die Maschine steht (Idle) und ein frischer Statusbericht da ist (settled in pseq.rs)
    pub fn settled(&self, timeout: f64) -> bool {
        let end = self.now() + timeout;
        let n = self.w.snap().reports;
        self.sleep(300.0);
        while self.now() < end {
            if self.stopped() {
                return false;
            }
            let st = self.state();
            if st == "Alarm" || !self.connected() {
                return false;
            }
            if st == "Idle" {
                self.sleep(250.0);
                if self.w.snap().reports == n {
                    self.fresh_status();
                }
                // Kam der Bericht spät (WLAN), war „Idle“ noch der Stand vor der Fahrt: weiter warten, nicht aufgeben
                if self.state() == "Idle" {
                    return true;
                }
                continue;
            }
            self.sleep(150.0);
        }
        false
    }

    /// Eine Zeile schicken; false (mit Meldung) bei Fehler/Alarm/Abbruch (step in pseq.rs)
    /// Anders als die App auch nach einem Auslösen des Wächters nicht mehr (dort ging danach noch ein „G90“ hinaus)
    pub fn step(&self, line: &str, timeout: f64) -> bool {
        if self.stopped() || self.tripped() {
            return false;
        }
        let a = self.send_and_wait(line, timeout, false);
        if !a.ok {
            // nach einem Stopp keine Fehlermeldung je Zeile
            if !self.stopped() {
                self.log(self.tv("pr.failed", &[("cmd", line.to_string()), ("e", self.err_of(&a))]));
            }
            return false;
        }
        !self.stopped()
    }

    // ---------------------------------------------------------------- Wächter

    /// pseq_start_guard: scharf machen und öfter nach dem Status fragen (alle 100 ms), solange er an ist
    pub fn start_guard(&self) {
        self.w.with_guard(|g| {
            g.on = true;
            g.tripped = "";
            g.hits = 0;
        });
        let (w, m) = (self.w.clone(), self.m.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(100));
            if !w.guard().on || !m.is_alive() {
                break;
            }
            let _ = m.realtime(RT_STATUS);
        });
    }
    pub fn stop_guard(&self) {
        self.w.with_guard(|g| {
            g.on = false;
            g.probing = false;
            g.own = false;
        });
    }
    fn gset(&self, f: impl FnOnce(&mut Guard)) {
        self.w.with_guard(f)
    }

    /// Ist der Taster wirklich geschlossen? Zwei frische Berichte nacheinander müssen „P“ zeigen
    fn still_closed(&self) -> bool {
        self.sleep(120.0);
        self.fresh_status();
        let a = self.contact();
        self.fresh_status();
        a && self.contact()
    }

    // ---------------------------------------------------------------- Antasten (Z)

    /// Software-Antasten mit Jog-Fahrten und Entprellung (probe_down in pseq.rs). Maschinen-Z beim Kontakt oder None
    fn probe_down(&self, dist: f64, feed: f64) -> Option<f64> {
        let mut left = dist;
        let mut glitches = 0;
        while left > 0.02 {
            let from = self.mpos(2);
            self.gset(|g| {
                g.probing = true;
                g.z0 = from;
            });
            let r = self.probe_once(left, feed);
            self.gset(|g| g.probing = false);
            let z = r?;
            if self.still_closed() {
                return Some(z);
            }
            glitches += 1;
            if glitches > 25 {
                self.log(self.t("pr.tooManyGlitches"));
                return None;
            }
            if glitches <= 3 {
                self.log(self.tv("pr.glitch", &[("z", fx(z, 2))]));
            }
            left -= (from - z).max(0.0);
        }
        self.log(self.t("pr.noContact"));
        None
    }

    /// eine Suchfahrt bis zum Kontakt (probe_once in pseq.rs)
    fn probe_once(&self, left: f64, feed: f64) -> Option<f64> {
        if !self.step(&format!("$J=G91 G21 Z-{} F{}", fx(left, 3), jn(feed)), 10000.0) {
            return None;
        }
        let mut hits = 0;
        let mut started = false;
        let end = self.now() + (left / feed) * 60000.0 + 8000.0;
        loop {
            self.fresh_status();
            if self.stopped() || self.tripped() || !self.connected() || self.state() == "Alarm" {
                return None;
            }
            let st = self.state();
            if st == "Jog" {
                started = true;
            }
            hits = if self.contact() { hits + 1 } else { 0 };
            if hits >= 2 {
                if self.realtime(RT_JOG_CANCEL).is_err() {
                    return None;
                }
                break;
            }
            if st == "Idle" && (started || self.now() > end - 7000.0) {
                self.log(self.t("pr.noContact"));
                return None;
            }
            if self.now() > end {
                let _ = self.realtime(RT_JOG_CANCEL);
                self.log(self.t("pr.noContact"));
                return None;
            }
        }
        if !self.settled(60000.0) {
            return None;
        }
        self.fresh_status();
        Some(self.mpos(2))
    }

    /// schnell suchen, 2 mm zurück, langsam messen (touch_at in pseq.rs)
    pub fn touch_at(&self, s: &ProbeSet, travel: f64, quiet: bool) -> Option<f64> {
        if !quiet {
            self.log(self.tv("pr.phaseSearch", &[("mm", jn(travel))]));
        }
        let Some(z1) = self.probe_down(travel, s.get("fast").min(150.0).max(10.0)) else {
            self.step("G90", 10000.0);
            return None;
        };
        self.gset(|g| g.away = true);
        let mut lifted = 0.0;
        loop {
            if !self.step("$J=G91 G21 Z2 F300", 10000.0) || !self.settled(60000.0) {
                self.gset(|g| g.away = false);
                return None;
            }
            lifted += 2.0;
            if !(lifted < 8.0 && self.still_closed()) {
                break;
            }
        }
        self.gset(|g| g.away = false);
        if !quiet {
            self.log(self.t("pr.phaseMeasure"));
        }
        let z2 = self.probe_down(lifted + 1.0, s.get("slow").min(30.0).max(1.0));
        if !self.step("G90", 10000.0) {
            return None;
        }
        let z2 = z2?;
        if z2 < z1 - 0.5 {
            self.log(self.tv("pr.unstable", &[("a", fx(z1, 2)), ("b", fx(z2, 2))]));
            return None;
        }
        Some(z2)
    }

    /// pseq_touch: Suchweg aus den Einstellungen, extra = so viel weiter
    pub fn touch(&self, s: &ProbeSet, extra: f64) -> bool {
        let travel = s.get("travel").max(1.0) + extra.max(0.0);
        self.touch_at(s, travel, false).is_some()
    }

    /// pseq_lift_up: relativ hochfahren; from_contact = direkt nach dem Antasten
    pub fn lift_up(&self, s: &ProbeSet, from_contact: bool) -> bool {
        let l = s.lift_mm();
        let mm = if from_contact { if l > 0.0 { l.max(2.0) } else { 5.0 } } else { l };
        if !(mm > 0.0) {
            return true;
        }
        self.log(self.tv("pr.phaseLift", &[("mm", jn(mm))]));
        self.gset(|g| g.away = from_contact);
        let ok = self.step(&format!("$J=G91 G21 Z{} F1000", fx(mm, 3)), 10000.0) && self.settled(60000.0);
        self.gset(|g| g.away = false);
        ok
    }

    /// pseq_pre_lift: nur so weit hoch, dass Z höchstens knapp unter der oberen Grenze steht. Gefahrene mm oder None
    pub fn pre_lift(&self, s: &ProbeSet) -> Option<f64> {
        let z = self.mpos(2);
        let up = (z + s.lift_mm()).min(-1.0) - z;
        if !(up > 0.05) {
            self.log(self.t("pr.phaseNoLift"));
            return Some(0.0);
        }
        self.log(self.tv("pr.phaseLift", &[("mm", jn(fx(up, 1).parse::<f64>().unwrap_or(f64::NAN)))]));
        if !self.step(&format!("G21 G91 G0 Z{}", fx(up, 3)), 10000.0) {
            return None;
        }
        if !self.step("G90", 10000.0) {
            return None;
        }
        self.settled(60000.0).then_some(up)
    }

    /// G90 ohne Konsolen-Zeile
    pub fn g90_quiet(&self) {
        self.send_and_wait("G90", 3000.0, true);
    }

    /// Frischer Statusbericht oder false (drei Anfragen ohne Antwort = Verbindung weg) – got_status in pseq.rs
    fn got_status(&self) -> bool {
        for _ in 0..3 {
            let n = self.w.snap().reports;
            self.fresh_status();
            if self.w.snap().reports != n {
                return true;
            }
            if self.stopped() || !self.connected() {
                return false;
            }
        }
        false
    }
}

/// Jog-Zeile von X/Y antasten (Machine::jog in pseq.rs): nur Achsen mit Weg (> 0,0005 mm), Vorschub gerundet
pub fn xy_jog_line(dx: f64, dy: f64, feed: f64) -> (String, String) {
    let axes: Vec<String> = [("X", dx), ("Y", dy)].iter().filter(|(_, v)| v.abs() > 5e-4).map(|(a, v)| format!("{a}{}", fx(*v, 3))).collect();
    let axes = axes.join(" ");
    (format!("$J=G91 G21 {axes} F{}", jn(js_round(feed))), axes)
}

impl Io for Pio {
    async fn jog(&mut self, dx: f64, dy: f64, feed: f64) -> Result<bool, Fail> {
        let (line, axes) = xy_jog_line(dx, dy, feed);
        if self.stopped() {
            return Ok(false);
        }
        if axes.is_empty() {
            return Ok(true);
        }
        let a = self.send_and_wait(&line, 10000.0, true);
        if !a.ok && !self.stopped() {
            self.log(self.tv("pr.failed", &[("cmd", format!("$J {axes}")), ("e", self.err_of(&a))]));
        }
        Ok(a.ok && !self.stopped())
    }
    async fn status(&mut self) -> Result<Option<XYState>, Fail> {
        if !self.connected() || !self.got_status() {
            return Ok(None);
        }
        let s = self.snap();
        Ok(Some(XYState { x: s.mpos[0], y: s.mpos[1], contact: s.pins.contains('P'), state: s.state }))
    }
    async fn cancel(&mut self) -> Result<(), Fail> {
        self.realtime(RT_JOG_CANCEL).map_err(|_| Fail::Other)
    }
    fn aborted(&mut self) -> Result<bool, Fail> {
        Ok(self.stopped() || self.tripped())
    }
    fn now(&mut self) -> Result<f64, Fail> {
        Ok(Pio::now(self))
    }
}

/// Eine Rechnung aus xyprobe.rs blockierend zu Ende führen: die Verbindung oben wartet selbst (nie „Pending“)
pub fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
    let mut f = std::pin::pin!(f);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

// ------------------------------------------------------------------ Abläufe (probeh.rs)

/// probe_guarded: Wächter an, Ablauf, Wächter aus, zurück auf G90 (nicht nach einem Stopp: dann bleibt es still),
/// nach einem Auslösen der Grund und der Hinweis
pub fn guarded<T>(io: &mut Pio, what: impl FnOnce(&mut Pio) -> T) -> T {
    io.start_guard();
    let r = what(io);
    io.stop_guard();
    let tripped = io.w.guard().tripped;
    if io.connected() && io.state() != "Alarm" && tripped.is_empty() && !io.stopped() {
        io.g90_quiet();
    }
    if !tripped.is_empty() {
        io.log(io.t(if tripped == "noStop" { "pr.guardNoStop" } else { "pr.guardWrongDir" }));
        io.log(io.t("pr.unlockHint"));
    }
    r
}

/// Tasterplatte: antasten, Z = Plattendicke, hoch (probe_plate)
pub fn plate_seq(io: &Pio, s: &ProbeSet) -> bool {
    io.log(io.t("pr.plateStart"));
    if !io.touch(s, 0.0) {
        return false;
    }
    // G21: Nach einem Programm in Zoll steht das Board noch auf G20, und aus 19 mm Platte würden 19 Zoll
    if !io.step(&format!("G21 G10 L20 P0 Z{}", fx(s.get("plate"), 3)), 10000.0) {
        return false;
    }
    io.lift_up(s, true);
    io.log(io.tv("pr.plateDone", &[("d", jn(s.get("plate")))]));
    true
}

/// Werkzeuglängensensor: hoch, zum Sensor, antasten, Z setzen, hoch (probe_sensor)
pub fn sensor_seq(io: &Pio, s: &ProbeSet, z: f64) -> bool {
    io.log(io.t("pr.sensorStart"));
    let Some(lifted) = io.pre_lift(s) else { return false };
    io.log(io.tv("pr.phaseTravel", &[("x", jn(s.get("sx"))), ("y", jn(s.get("sy")))]));
    if !io.step(&format!("G21 G90 G53 G0 X{} Y{}", fx(s.get("sx"), 3), fx(s.get("sy"), 3)), 60000.0) {
        return false;
    }
    if !io.settled(60000.0) {
        return false;
    }
    if !io.touch(s, lifted) {
        return false;
    }
    if !io.step(&format!("G21 G10 L20 P0 Z{}", fx(z, 3)), 10000.0) {
        return false;
    }
    io.lift_up(s, true);
    io.log(io.tv("pr.sensorDone", &[("z", fx(z, 2))]));
    true
}

// ------------------------------------------------------------------ X/Y antasten (xyph.rs)

/// Einstellungen des Abschnitts (cnc_craft_xyprobe): tip, side, search, along (clean_xy), kind, vx, vy; Ecke und Richtung
/// werden nicht gemerkt
#[derive(Clone, Debug, PartialEq)]
pub struct XySet {
    pub tip: f64,
    pub side: f64,
    pub search: f64,
    pub along: f64,
    pub kind: String,
    pub vx: f64,
    pub vy: f64,
    pub cx: f64,
    pub cy: f64,
    pub dir: String,
    /// Ecke + Winkel: Abstand der zwei Punkte an der Kante
    pub span: f64,
    /// Ergebnis von „Ecke + Winkel“ in Grad (nicht gespeichert); None = nichts gemessen
    pub angle: Option<f64>,
}
/// Grenzen für `span` (so weit fährt die Spitze neben dem Teil her)
const SPAN: (f64, f64, f64) = (60.0, 20.0, 500.0);
pub const XY_KEY: &str = "cnc_craft_xyprobe";
pub const XY_KINDS: [&str; 6] = ["outer", "inner", "edge", "hole", "part", "turn"];

impl XySet {
    /// load in xyprobew.rs
    pub fn load(raw: Option<&Value>) -> Self {
        let raw = raw.cloned().unwrap_or(Value::Null);
        let c = xyprobe::clean_xy(&if raw.is_object() { raw.clone() } else { json!({}) });
        let n = |k: &str| c[k].as_f64().unwrap_or(0.0);
        let v = |k: &str| raw[k].as_f64().filter(|v| v.abs() < 10000.0).unwrap_or(0.0);
        XySet {
            tip: n("tip"),
            side: n("side"),
            search: n("search"),
            along: n("along"),
            kind: raw["kind"].as_str().filter(|k| XY_KINDS.contains(k)).unwrap_or(XY_KINDS[0]).to_string(),
            vx: v("vx"),
            vy: v("vy"),
            cx: -1.0,
            cy: -1.0,
            dir: "xp".into(),
            span: raw["span"].as_f64().filter(|v| v.is_finite()).unwrap_or(SPAN.0).clamp(SPAN.1, SPAN.2),
            angle: None,
        }
    }
    pub fn to_json(&self) -> String {
        json!({ "tip": self.tip, "side": self.side, "search": self.search, "along": self.along, "kind": self.kind, "vx": self.vx, "vy": self.vy, "span": self.span }).to_string()
    }
    /// ein Feld ändern wie im Abschnitt: vx/vy auf ±9999, sonst clean_xy
    pub fn set_field(&mut self, k: &str, v: f64) {
        if !v.is_finite() {
            return;
        }
        match k {
            "vx" => self.vx = v.clamp(-9999.0, 9999.0),
            "vy" => self.vy = v.clamp(-9999.0, 9999.0),
            "span" => self.span = v.clamp(SPAN.1, SPAN.2),
            _ => {
                let c = xyprobe::clean_xy(&json!({ k: v }));
                let x = c[k].as_f64().unwrap_or(v);
                match k {
                    "tip" => self.tip = x,
                    "side" => self.side = x,
                    "search" => self.search = x,
                    "along" => self.along = x,
                    _ => {}
                }
            }
        }
    }
    pub fn opts(&self) -> XYOpts {
        XYOpts { tip: self.tip, side: self.side, search: self.search, along: self.along }
    }
}

/// Seiten für „Mitte des Teils“ (gemessen in Maschinen-X/Y; gelten bis Trennen/Alarm/Referenzfahrt)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sides {
    pub left: Option<f64>,
    pub right: Option<f64>,
    pub front: Option<f64>,
    pub back: Option<f64>,
}
impl Sides {
    fn get(&self, k: &str) -> Option<f64> {
        match k {
            "left" => self.left,
            "right" => self.right,
            "front" => self.front,
            "back" => self.back,
            _ => None,
        }
    }
    fn put(&mut self, k: &str, v: Option<f64>) {
        match k {
            "left" => self.left = v,
            "right" => self.right = v,
            "front" => self.front = v,
            "back" => self.back = v,
            _ => {}
        }
    }
    pub fn count(&self) -> usize {
        [self.left, self.right, self.front, self.back].iter().filter(|v| v.is_some()).count()
    }
}

/// Kante → Seite: nach +X getastet ist die linke Seite usw. (side_of in xyph.rs)
pub fn side_of(dir: &str) -> &'static str {
    match dir {
        "xp" => "left",
        "xn" => "right",
        "yp" => "front",
        "yn" => "back",
        _ => "",
    }
}

/// Nullpunkt setzen: die Spitze steht still; Versatz aus der frischen Position (set_zero in xyph.rs)
fn xy_set_zero(io: &Pio, found: (Option<f64>, Option<f64>), val: (f64, f64)) -> bool {
    if !io.settled(60000.0) {
        return false;
    }
    io.fresh_status();
    let pos = (io.mpos(0), io.mpos(1));
    if !(pos.0.is_finite() && pos.1.is_finite() && val.0.is_finite() && val.1.is_finite()) {
        return false;
    }
    let Some(line) = xyprobe::zero_line(pos, found, val) else { return false };
    if !io.step("G21", 10000.0) {
        return false;
    }
    io.step(&line, 10000.0)
}

/// Ergebnis eines Versuchs: (geklappt, Ergebnis-Zeile)
pub fn xy_attempt(io: &mut Pio, o: &mut XySet, sides: &mut Sides) -> (bool, String) {
    io.gset(|g| g.own = true);
    let r = xy_what(io, o, sides);
    io.gset(|g| g.own = false);
    let (ok, text) = match r {
        Ok(Some(t)) => (true, t),
        Ok(None) => (false, String::new()),
        Err(c) => (false, io.t(&format!("xyp.err.{c}"))),
    };
    if !text.is_empty() {
        io.log(format!("[X/Y] {text}"));
    }
    (ok, text)
}

fn xy_what(io: &mut Pio, o: &mut XySet, sides: &mut Sides) -> Result<Option<String>, &'static str> {
    let val = (o.vx, o.vy);
    let opts = o.opts();
    let n2 = |v: f64| fx(v, 2);
    let code = |e: Fail| match e {
        Fail::Code(c) => c,
        _ => "lost",
    };
    match o.kind.as_str() {
        "outer" | "inner" => {
            let corner = Corner { cx: o.cx, cy: o.cy };
            let r = if o.kind == "outer" { block_on(xyprobe::probe_outer_corner(io, corner, &opts)) } else { block_on(xyprobe::probe_inner_corner(io, corner, &opts)) };
            let (x, y) = r.map_err(code)?;
            if !xy_set_zero(io, (Some(x), Some(y)), val) {
                return Ok(None);
            }
            Ok(Some(io.tv("xyp.doneCorner", &[("x", n2(o.vx)), ("y", n2(o.vy))])))
        }
        // Ecke und Winkel: der Auftrag wird beim Start um den Nullpunkt mitgedreht (run.rs). Soll die Ecke nicht 0/0 sein,
        // dreht sich auch ihr Wert mit – sonst läge der gedrehte Auftrag daneben
        "turn" => {
            let corner = Corner { cx: o.cx, cy: o.cy };
            let (deg, x, y) = block_on(xyprobe::probe_turned_corner(io, corner, o.span, &opts)).map_err(code)?;
            let deg = if deg.abs() < crate::turnjob::STRAIGHT { 0.0 } else { deg };
            if !xy_set_zero(io, (Some(x), Some(y)), crate::turnjob::turned(val, deg, [0.0; 2])) {
                return Ok(None);
            }
            o.angle = Some(deg);
            let key = if deg == 0.0 { "xyp.doneStraight" } else { "xyp.doneTurn" };
            Ok(Some(io.tv(key, &[("deg", crate::run::deg_text(deg)), ("x", n2(o.vx)), ("y", n2(o.vy))])))
        }
        "hole" => {
            let (x, y, w, h) = block_on(xyprobe::probe_hole(io, &opts)).map_err(code)?;
            if !xy_set_zero(io, (Some(x), Some(y)), val) {
                return Ok(None);
            }
            Ok(Some(io.tv("xyp.doneHole", &[("w", n2(w)), ("h", n2(h)), ("x", n2(o.vx)), ("y", n2(o.vy))])))
        }
        _ => {
            let dir = o.dir.clone();
            let e = block_on(xyprobe::probe_edge(io, &dir, &opts)).map_err(code)?;
            let is_x = dir.starts_with('x');
            let axis = if is_x { "X" } else { "Y" }.to_string();
            let v = if is_x { o.vx } else { o.vy };
            let on_axis = |v: f64| if is_x { (Some(v), None) } else { (None, Some(v)) };
            if o.kind == "edge" {
                if !xy_set_zero(io, on_axis(e), val) {
                    return Ok(None);
                }
                return Ok(Some(io.tv("xyp.doneEdge", &[("axis", axis), ("v", n2(v))])));
            }
            let side = side_of(&dir);
            sides.put(side, Some(e));
            let c = xyprobe::sides_centre(sides.left, sides.right, sides.front, sides.back);
            let done = c[if is_x { "x" } else { "y" }].as_f64();
            if let Some(m) = done {
                if !xy_set_zero(io, on_axis(m), val) {
                    return Ok(None);
                }
            } else {
                let both = if is_x { ["left", "right"] } else { ["front", "back"] }.iter().all(|k| sides.get(k).is_some());
                if both {
                    sides.put(side, None);
                    return Err("size");
                }
            }
            let text = match done {
                None => io.tv("xyp.sideOk", &[("side", io.t(&format!("xyp.side.{side}")))]),
                Some(_) => {
                    let w = c[if is_x { "w" } else { "h" }].as_f64().unwrap_or(f64::NAN);
                    io.tv("xyp.doneMid", &[("axis", axis), ("w", n2(w)), ("v", n2(v))])
                }
            };
            // nächste noch fehlende Seite vorschlagen
            for d in ["xp", "xn", "yp", "yn"] {
                if sides.get(side_of(d)).is_none() {
                    o.dir = d.into();
                    break;
                }
            }
            Ok(Some(text))
        }
    }
}

// ------------------------------------------------------------------ Maschinengrenzen vor dem Fahren

/// Stand für die Grenzen: Einstellungen ($130–$132, $22, $23, $27), Lage, referenziert?
pub struct LimitHere<'a> {
    pub settings: &'a HashMap<String, String>,
    pub mpos: [f64; 3],
    pub wpos: [f64; 3],
    pub home_lost: bool,
}

/// Ergebnis: Ok(Hinweise) = darf fahren (vielleicht mit Warnung), Err(Text) = nicht fahren
pub fn limits_for(points: &[[Option<f64>; 3]], h: &LimitHere, tx: &Texts) -> Result<Vec<String>, String> {
    use crate::softlimits::{check_limits, scan_job_extents, LimitEnv, ScanStart};
    let snum = |k: &str| crate::importdxf::parse_float(h.settings.get(k).map_or("", String::as_str));
    let int32 = |x: f64| if x.is_finite() { (x.trunc() as i64) as i32 } else { 0 };
    let wco: Vec<f64> = (0..3).map(|i| h.mpos[i] - h.wpos[i]).collect();
    let start = ScanStart { wpos: Some(h.wpos.to_vec()), wco: Some(wco), active_wcs: None };
    let env = LimitEnv {
        travel: vec![snum("$130"), snum("$131"), snum("$132")],
        home_dir_mask: int32(snum("$23")) as i64,
        pulloff: snum("$27"),
        homed: (int32(snum("$22")) & 1) == 1 && !h.home_lost,
        mpos: h.mpos.to_vec(),
        wpos: h.wpos.to_vec(),
        skip: Some(vec![]),
    };
    let mut lines = vec!["G21".to_string()];
    for p in points {
        let axes: Vec<String> = p.iter().zip(["X", "Y", "Z"]).filter_map(|(v, a)| v.map(|v| format!("{a}{}", fx(v, 3)))).collect();
        if !axes.is_empty() {
            lines.push(format!("G53 G0 {}", axes.join(" ")));
        }
    }
    let ext = scan_job_extents(&lines, &start);
    let res = check_limits(&ext, &env);
    let mut out = vec![];
    if res.not_homed {
        out.push(format!("⚠ {}", tx.t("lim.notHomed")));
    }
    if !res.no_settings.is_empty() {
        out.push(format!("⚠ {}", tx.tv("lim.noSettings", &[("axes", res.no_settings.join(", "))])));
    }
    if !res.unknown_axes.is_empty() {
        out.push(format!("⚠ {}", tx.tv("lim.unknownPos", &[("axes", res.unknown_axes.join(", "))])));
    }
    if res.over.is_empty() {
        return Ok(out);
    }
    let list: Vec<String> = res
        .over
        .iter()
        .map(|o| {
            let by = fx(o.by, 2);
            if o.kind == "span" {
                tx.tv("lim.span", &[("axis", o.axis.clone()), ("by", by)])
            } else {
                tx.tv("lim.over", &[("axis", o.axis.clone()), ("by", by), ("dir", if o.kind == "+" { "+" } else { "−" }.into())])
            }
        })
        .collect();
    Err(format!("⛔ {}", tx.tv("nat.pr.limits", &[("list", list.join(", "))])))
}

/// Äußerste Punkte (Maschinen-Koordinaten) eines X/Y-Versuchs ab der Lage `m`: Z bleibt
pub fn xy_envelope(o: &XySet, m: [f64; 3]) -> Vec<[Option<f64>; 3]> {
    let (s, a) = (o.search, o.along);
    let p = |dx: f64, dy: f64| [Some(m[0] + dx), Some(m[1] + dy), None];
    match o.kind.as_str() {
        // erst `along` quer, dann suchen; dazu die andere Kante
        "outer" => vec![p(0.0, -o.cy * a), p(-o.cx * s, -o.cy * a), p(-o.cx * a, 0.0), p(-o.cx * a, -o.cy * s)],
        "turn" => {
            let far = a + o.span;
            vec![p(-o.cx * a, -o.cy * s), p(-o.cx * far, 0.0), p(-o.cx * far, -o.cy * s), p(0.0, -o.cy * a), p(-o.cx * s, -o.cy * a)]
        }
        "inner" => vec![p(o.cx * s, 0.0), p(0.0, o.cy * s)],
        "hole" => vec![p(-s, 0.0), p(s, 0.0), p(0.0, -s), p(0.0, s)],
        _ => match o.dir.as_str() {
            "xp" => vec![p(s, 0.0)],
            "xn" => vec![p(-s, 0.0)],
            "yp" => vec![p(0.0, s)],
            _ => vec![p(0.0, -s)],
        },
    }
}

// ------------------------------------------------------------------ Nullfahrt (connw.rs, zerohome.rs)

/// $H abwarten, dann erst X/Y dort auf 0 – bei allem anderen bleibt der Nullpunkt
pub fn zero_home(io: &Pio, job: &dyn Fn() -> bool) -> bool {
    use crate::zerohome::{zero_home_step, ZeroHome, ZERO_HOME_TIMEOUT};
    if !io.send_and_wait("$H", ZERO_HOME_TIMEOUT, false).ok {
        return false;
    }
    let mut waited = 0.0;
    loop {
        let same = io.connected() && !io.stopped() && !job();
        match zero_home_step(same, &io.state(), waited) {
            ZeroHome::Stop => return false,
            ZeroHome::Zero => break,
            ZeroHome::Wait => {}
        }
        std::thread::sleep(Duration::from_millis(100));
        waited += 100.0;
    }
    if io.stopped() {
        return false;
    }
    io.send_and_wait(&crate::rules::zero_command("XY"), 6000.0, false).ok
}

// ------------------------------------------------------------------ Koordinatensystem (wcssync.rs)

/// $G lesen (die Antwort zeigt die Konsole nicht)
fn wcs_read(io: &Pio) -> bool {
    io.w.mute_gc(true);
    let a = io.send_and_wait("$G", 3000.0, true);
    if !a.ok {
        io.w.mute_gc(false);
    }
    a.ok
}

/// System gewählt (Auswahlfeld, wcs_select)
pub fn wcs_select(io: &Pio, w: &str) {
    let a = io.send_and_wait(w, 3000.0, false);
    if !a.ok {
        io.log(io.tv("wcs.failed", &[("w", w.into())]));
        return;
    }
    io.w.set_wanted(w);
    wcs_read(io);
    io.log(io.tv("wcs.selected", &[("w", w.into())]));
}

/// System lesen und, falls nötig, die Wahl des Nutzers wieder herstellen (sync). `locked` wird vor dem Umstellen gefragt.
/// Gibt zurück, ob $G beantwortet wurde.
pub fn wcs_sync(io: &Pio, locked: &dyn Fn() -> bool) -> bool {
    if !wcs_read(io) {
        return false;
    }
    let (have, want) = io.w.wcs();
    if want.is_empty() || have == want || locked() || io.stopped() {
        return true;
    }
    if !io.send_and_wait(&want, 3000.0, true).ok {
        return true;
    }
    wcs_read(io);
    if io.w.wcs().0 == want {
        let from = if have.is_empty() { "?".to_string() } else { have };
        io.log(io.tv("wcs.restored", &[("w", want), ("from", from)]));
    }
    true
}

// ------------------------------------------------------------------ Kamera-Nullpunkt (camzerow.rs)

pub const CAM_KEY: &str = "cnc_craft_camera";
const SAFE_Z: f64 = 5.0;
const DRIVE_FEED: f64 = 1500.0;

/// Was die Fahrt braucht, gelesen in der Oberfläche
pub struct CamIn {
    pub ox: f64,
    pub oy: f64,
    pub top_z: Option<f64>,
    pub bed: (f64, f64),
}

/// drivePlanSafe (cameraOffsetRust.ts) und mehr: Z nur hoch, die Seitwärts-Fahrt ohne Z, der Nullpunkt nur X/Y
pub fn cam_plan_safe(p: &Value, mpos_z: f64) -> bool {
    let s = |k: &str| p[k].as_str();
    let (Some(lift), Some(mv), Some(zero)) = (s("liftCmd"), s("moveCmd"), s("zeroCmd")) else { return false };
    let lift_to = p["liftTo"].as_f64().unwrap_or(f64::NAN);
    lift_to.is_finite()
        && lift_to >= mpos_z - 1e-6
        && p["outside"].is_array()
        && p["target"].is_array()
        && (lift.is_empty() || lift.starts_with("$J=G53 G21 Z"))
        && mv.starts_with("$J=G91 G21 X")
        && !mv.contains('Z')
        && zero == "G10 L20 P0 X0 Y0"
}

/// den Plan wie die App (drive_plan in cameraoffset.rs) mit der gerade gemeldeten Lage
pub fn cam_plan(c: &CamIn, mpos: [f64; 3], wpos: [f64; 3]) -> Value {
    crate::cameraoffset::drive_plan(c.ox, c.oy, &mpos, &wpos, SAFE_Z, c.top_z, c.bed.0, c.bed.1, DRIVE_FEED)
}

/// G21 und dann der Nullpunkt-Befehl (send_zero)
pub fn cam_send_zero(io: &Pio, cmd: &str) -> bool {
    if !io.send_and_wait("G21", 3000.0, false).ok {
        io.log(io.tv("camz.log.failed", &[("cmd", "G21".into())]));
        return false;
    }
    if !io.send_and_wait(cmd, 3000.0, false).ok {
        io.log(io.tv("camz.log.failed", &[("cmd", cmd.into())]));
        return false;
    }
    let w = io.w.wcs().0;
    io.log(io.tv("camz.log.done", &[("wcs", if w.is_empty() { "G5x".into() } else { w })]));
    true
}

/// Warten, bis die Maschine steht; false bei Alarm, Trennen, Zeitablauf (oder Stopp)
fn wait_stopped(io: &Pio, timeout_ms: f64) -> bool {
    let end = io.now() + timeout_ms;
    io.sleep(300.0);
    while io.now() < end {
        if !io.connected() || io.state() == "Alarm" || io.stopped() {
            return false;
        }
        if io.state() == "Idle" {
            io.fresh_status();
            // sonst war „Idle“ noch der Stand vor der Fahrt (siehe settled): weiter warten, nicht aufgeben
            if io.state() == "Idle" {
                return true;
            }
        }
        io.sleep(150.0);
    }
    false
}

/// Fahrt zum Fadenkreuz und dort X0 Y0 (drive in camzerow.rs); `check` prüft den Plan gegen die Maschinengrenzen
pub fn cam_drive(io: &Pio, c: &CamIn, check: &dyn Fn(&Value, [f64; 3], [f64; 3]) -> Result<(), String>) -> bool {
    let not_arrived = || {
        io.log(io.t("camz.log.notArrived"));
        false
    };
    io.fresh_status();
    let s = io.snap();
    let plan = cam_plan(c, s.mpos, s.wpos);
    // nur ein Plan, der Z höchstens hebt, bevor es seitwärts geht, wird gefahren
    if !cam_plan_safe(&plan, s.mpos[2]) {
        io.log(io.t("nat.camz.unsafe"));
        return false;
    }
    if io.stopped() {
        return not_arrived();
    }
    if plan["outside"].as_array().is_some_and(|a| !a.is_empty()) {
        io.log(io.t("camz.dlg.outside"));
        return false;
    }
    if let Err(e) = check(&plan, s.mpos, s.wpos) {
        io.log(e);
        return false;
    }
    let lift = plan["liftCmd"].as_str().unwrap_or("").to_string();
    if !lift.is_empty() {
        if !io.send_and_wait(&lift, 10000.0, false).ok {
            if !io.stopped() {
                io.log(io.tv("camz.log.failed", &[("cmd", lift)]));
                return false;
            }
            return not_arrived();
        }
        if !wait_stopped(io, 60000.0) {
            return not_arrived();
        }
        // Z nicht oben (Abbruch, Fahrt abgelehnt): dann auch nicht seitwärts
        if io.mpos(2) < plan["liftTo"].as_f64().unwrap_or(f64::NAN) - 0.02 || !io.mpos(2).is_finite() {
            return not_arrived();
        }
    }
    if io.stopped() {
        return not_arrived();
    }
    let mv = plan["moveCmd"].as_str().unwrap_or("").to_string();
    if !io.send_and_wait(&mv, 10000.0, false).ok {
        if !io.stopped() {
            io.log(io.tv("camz.log.failed", &[("cmd", mv)]));
            return false;
        }
        return not_arrived();
    }
    if !wait_stopped(io, 120000.0) {
        return not_arrived();
    }
    let target: Vec<f64> = plan["target"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
    if !crate::cameraoffset::has_arrived(&io.snap().mpos, &target) || io.stopped() {
        return not_arrived();
    }
    cam_send_zero(io, plan["zeroCmd"].as_str().unwrap_or(""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::mach::Link;

    fn en() -> Texts {
        Texts::new("en")
    }

    /// Board an eine Verbindung, warten bis der erste Bericht da ist
    fn setup(pos: [f64; 3], wco: [f64; 3], contact: Contact) -> (Link, Board) {
        let (b, rd, wr) = Board::start(pos, wco, contact);
        // Kontakt als fester Körper: die gemessene Höhe hängt nicht an der Rechnerlast
        b.sim.lock().unwrap().solid = true;
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        let h = link.handle().unwrap();
        while link.watch.snap().reports == 0 {
            let _ = h.realtime(RT_STATUS);
            assert!(t0.elapsed() < Duration::from_secs(60), "no status");
            std::thread::sleep(Duration::from_millis(10));
        }
        (link, b)
    }

    fn pio(link: &Link) -> (Pio, Arc<Mutex<Vec<String>>>) {
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(move |s| o.lock().unwrap().push(s)));
        (io, out)
    }

    fn set() -> ProbeSet {
        ProbeSet::load(None)
    }

    /// was die App-Abläufe (pseq.rs + probeh.rs) Schritt für Schritt schicken, aus dem Code abgelesen:
    /// schnell suchen (fast höchstens 150), Jog-Abbruch beim Kontakt, 2 mm hoch, langsam 2 + 1 mm suchen, G90,
    /// Z setzen, um `lift` hoch, am Ende G90 (still)
    fn plate_lines(travel: &str, z: &str) -> Vec<String> {
        [&format!("$J=G91 G21 Z-{travel} F150"), "<0x85>", "$J=G91 G21 Z2 F300", "$J=G91 G21 Z-3.000 F25", "<0x85>", "G90", &format!("G21 G10 L20 P0 Z{z}"), "$J=G91 G21 Z10.000 F1000", "G90"]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    /// Platte 15 mm unter dem Fräser (Maschinen-Z −5 → Oberseite −20)
    fn plate_at(z: f64) -> Contact {
        Box::new(move |p: [f64; 3]| p[2] <= z)
    }

    #[test]
    fn plate_probe_sends_what_the_app_sends() {
        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], plate_at(-20.0));
        let (mut io, out) = pio(&link);
        assert!(guarded(&mut io, |io| plate_seq(io, &set())));
        assert_eq!(b.lines(), plate_lines("50.000", "20.000"));
        // Z = 20 auf der Platte: Versatz = Kontakt − 20 (Kontakt knapp unter −20, langsam gemessen)
        let wco = b.wco();
        // 0,5 statt 0,1 wie beim XY-Test: unter Volllast verschiebt der Takt des Schein-Boards den Kontakt um ~0,2 mm;
        // die Befehlsfolge oben bleibt exakt
        assert!((wco[2] - (-40.0)).abs() < 0.5, "{wco:?}");
        let log = out.lock().unwrap().clone();
        let t = en();
        assert!(log.contains(&t.tv("pr.plateDone", &[("d", "20".into())])), "{log:?}");
        assert!(log.contains(&t.tv("pr.phaseSearch", &[("mm", "50".into())])), "{log:?}");
        assert!(!io.w.guard().on);
    }

    /// after a program in inches (G20) the board still counts in inches: plate, sensor and height map must not
    #[test]
    fn probing_after_an_inch_program_stays_in_millimetres() {
        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], plate_at(-20.0));
        let (mut io, _) = pio(&link);
        assert!(io.step("G20", 3000.0));
        assert!(guarded(&mut io, |io| plate_seq(io, &set())));
        assert!((b.wco()[2] + 40.0).abs() < 0.5, "{:?}", b.wco());

        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], Box::new(|p: [f64; 3]| p[2] <= -30.0 && (p[0] - 10.0).abs() < 1.0));
        let (mut io, _) = pio(&link);
        let mut s = set();
        s.set("sx", 10.0);
        s.set("sy", 20.0);
        assert!(io.step("G20", 3000.0));
        assert!(guarded(&mut io, |io| sensor_seq(io, &s, 20.0)));
        let (p, w) = (b.pos(), b.wco());
        assert!((p[0] - 10.0).abs() < 1e-6 && (p[1] - 20.0).abs() < 1e-6 && (w[2] + 50.0).abs() < 0.5, "{p:?} {w:?}");

        s.zero = 1.5;
        assert_eq!(s.zero_line(), "G21 G10 L20 P0 Z1.5");
    }

    #[test]
    fn sensor_sends_what_the_app_sends() {
        let (link, b) = setup([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], Box::new(|p: [f64; 3]| p[2] <= -30.0 && (p[0] - 10.0).abs() < 1.0));
        let (mut io, _) = pio(&link);
        let mut s = set();
        s.set("sx", 10.0);
        s.set("sy", 20.0);
        s.set("sensorSet", 1.0);
        let z = s.get("sensorH") - s.get("material");
        assert!(guarded(&mut io, |io| sensor_seq(io, &s, z)));
        // erst hoch bis −1 (4 mm), G90, zum Sensor, dann wie die Platte mit 4 mm mehr Suchweg
        let mut want: Vec<String> = ["G21 G91 G0 Z4.000", "G90", "G21 G90 G53 G0 X10.000 Y20.000"].iter().map(|s| s.to_string()).collect();
        want.extend(plate_lines("54.000", "20.000"));
        assert_eq!(b.lines(), want);
        let p = b.pos();
        assert!((p[0] - 10.0).abs() < 1e-6 && (p[1] - 20.0).abs() < 1e-6);
    }

    /// Stopp mitten in der Suche: Halt, Jog-Abbruch, dann Reset – und vom Ablauf keine Zeile mehr
    #[test]
    fn stop_while_probing_holds_then_resets_and_stays_stopped() {
        let (mut link, b) = setup([0.0, 0.0, -5.0], [0.0; 3], plate_at(-80.0));
        let (mut io, out) = pio(&link);
        link.probing.store(true, Ordering::SeqCst);
        let run = std::thread::spawn(move || guarded(&mut io, |io| plate_seq(io, &set())));
        let t0 = Instant::now();
        while !(b.lines().len() == 1 && link.watch.snap().state == "Jog") {
            assert!(t0.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        // Stopp muss den Zustand kennen (wie in der App über die Statusberichte)
        let _ = link.poll(&en());
        link.stop().unwrap();
        assert!(!run.join().unwrap());
        std::thread::sleep(Duration::from_millis(600));
        let lines = b.lines();
        assert_eq!(lines, vec!["$J=G91 G21 Z-50.000 F150", "<!>", "<0x85>", "<0x18>"], "{:?}", out.lock().unwrap());
        link.probing.store(false, Ordering::SeqCst);
        link.close_blocking();
    }

    #[test]
    fn no_contact_sets_nothing() {
        let (link, b) = setup([0.0, 0.0, -5.0], [0.0; 3], Box::new(|_| false));
        let (mut io, out) = pio(&link);
        let mut s = set();
        s.set("travel", 10.0);
        assert!(!guarded(&mut io, |io| plate_seq(io, &s)));
        // wie die App: nach dem Suchweg G90, am Ende G90 (still)
        assert_eq!(b.lines(), vec!["$J=G91 G21 Z-10.000 F150", "G90", "G90"]);
        assert!(out.lock().unwrap().contains(&en().t("pr.noContact")));
    }

    #[test]
    fn alarm_while_probing_sets_nothing() {
        let (link, b) = setup([0.0, 0.0, -5.0], [0.0; 3], Box::new(|_| false));
        let (mut io, out) = pio(&link);
        let run = std::thread::spawn(move || guarded(&mut io, |io| plate_seq(io, &set())));
        let t0 = Instant::now();
        while b.lines().is_empty() {
            assert!(t0.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        b.raise_alarm(2);
        assert!(!run.join().unwrap());
        // G90 nach der Suche bekommt error:9 (Alarm), danach nichts mehr – kein G10
        assert_eq!(b.lines(), vec!["$J=G91 G21 Z-50.000 F150", "G90"]);
        let log = out.lock().unwrap().clone();
        assert!(log.iter().any(|l| l.starts_with("[Probe]") || l.contains("G90")), "{log:?}");
    }

    /// Z fährt beim Antasten nach oben ($3 falsch): Wächter hält an und setzt zurück, danach nichts mehr
    #[test]
    fn guard_trips_when_z_goes_up() {
        let (link, b) = setup([0.0, 0.0, -40.0], [0.0; 3], Box::new(|_| false));
        b.sim.lock().unwrap().invert_z = true;
        let (mut io, out) = pio(&link);
        assert!(!guarded(&mut io, |io| plate_seq(io, &set())));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(b.lines(), vec!["$J=G91 G21 Z-50.000 F150", "<!>", "<0x18>"]);
        let log = out.lock().unwrap().clone();
        assert!(log.contains(&en().t("pr.guardWrongDir")) && log.contains(&en().t("pr.unlockHint")), "{log:?}");
    }

    /// Werkstück 100 × 100 ab Maschine (0, 0); Spitze Ø 3 als Punkt mit Radius 1,5
    fn block(p: [f64; 3]) -> bool {
        let dx = (0.0 - p[0]).max(p[0] - 100.0).max(0.0);
        let dy = (0.0 - p[1]).max(p[1] - 100.0).max(0.0);
        (dx * dx + dy * dy).sqrt() <= 1.5
    }

    fn xy(kind: &str) -> XySet {
        let mut o = XySet::load(None);
        o.kind = kind.into();
        o
    }

    /// Außenecke vorne links: nur X/Y-Jogs (kein Z), dann G21 und der Nullpunkt genau an der Ecke
    #[test]
    fn outer_corner_zero_at_the_corner() {
        let (link, b) = setup([-5.0, -5.0, -10.0], [-50.0, -50.0, -30.0], Box::new(block));
        let (mut io, out) = pio(&link);
        let mut o = xy("outer");
        let mut sides = Sides::default();
        let (ok, _) = guarded(&mut io, |io| xy_attempt(io, &mut o, &mut sides));
        assert!(ok, "{:?}", out.lock().unwrap());
        let lines = b.lines();
        let n = lines.len();
        // am Ende G21, der Nullpunkt, dann (wie die App nach jedem Antasten) G90
        assert_eq!((lines[n - 3].as_str(), lines[n - 1].as_str()), ("G21", "G90"), "{lines:?}");
        assert!(lines[n - 2].starts_with("G10 L20 P0 X") && lines[n - 2].contains(" Y"), "{lines:?}");
        for l in &lines[..n - 3] {
            assert!(l == "<0x85>" || (l.starts_with("$J=G91 G21 ") && !l.contains('Z')), "{l}");
        }
        // die Ecke (0, 0) ist jetzt X0 Y0 – auf einige Zehntel genau: das Schein-Board fährt in Echtzeit (10× schneller),
        // die Kontaktlage hängt also davon ab, wie schnell die Berichte bei voller Rechnerlast kommen (die Rechnung selbst
        // ist der Zwilling xyprobe.rs der App mit eigenen Tests)
        let wco = b.wco();
        assert!(wco[0].abs() < 0.5 && wco[1].abs() < 0.5, "{wco:?}");
        // zurück am Anfang
        let p = b.pos();
        assert!((p[0] + 5.0).abs() < 0.05 && (p[1] + 5.0).abs() < 0.05 && p[2] == -10.0, "{p:?}");
    }

    /// Schief liegendes Teil: der Nullpunkt liegt auf der Ecke, der Winkel kommt heraus, Z bewegt sich nicht
    #[test]
    fn crooked_corner_gives_zero_and_angle() {
        // Teil 150 × 120, um 3° gegen den Uhrzeigersinn um die Ecke (0, 0) gedreht
        let lean = |p: [f64; 3]| {
            let (x, y) = crate::turnjob::turned((p[0], p[1]), -3.0, [0.0; 2]);
            block([x, y, p[2]])
        };
        let (link, b) = setup([-5.0, -8.0, -10.0], [-50.0, -50.0, -30.0], Box::new(lean));
        let (mut io, out) = pio(&link);
        let mut o = xy("turn");
        o.set_field("span", 40.0);
        let (ok, text) = guarded(&mut io, |io| xy_attempt(io, &mut o, &mut Sides::default()));
        assert!(ok, "{text} {:?}", out.lock().unwrap());
        // Winkel und Ecke nur grob: das Schein-Board fährt in Echtzeit (siehe outer_corner_zero_at_the_corner)
        let deg = o.angle.expect("angle");
        assert!((deg - 3.0).abs() < 0.8, "{deg}");
        let wco = b.wco();
        assert!(wco[0].abs() < 0.8 && wco[1].abs() < 0.8, "{wco:?}");
        let lines = b.lines();
        assert_eq!(lines.iter().filter(|l| l.starts_with("G10")).count(), 1, "{lines:?}");
        assert!(lines.iter().all(|l| l.starts_with("G10") || !l.contains('Z')), "{lines:?}");
        let p = b.pos();
        assert!((p[0] + 5.0).abs() < 0.05 && (p[1] + 8.0).abs() < 0.05 && p[2] == -10.0, "{p:?}");
        // Abstand der Punkte bleibt gespeichert, der Winkel nicht
        let back = XySet::load(Some(&serde_json::from_str(&o.to_json()).unwrap()));
        assert_eq!((back.kind.as_str(), back.span, back.angle), ("turn", 40.0, None));
        o.set_field("span", 5.0);
        assert_eq!(o.span, 20.0);
    }

    #[test]
    fn xy_jog_lines_like_the_app() {
        assert_eq!(xy_jog_line(0.5, 0.0, 100.0).0, "$J=G91 G21 X0.500 F100");
        assert_eq!(xy_jog_line(0.0, -0.66667, 99.6).0, "$J=G91 G21 Y-0.667 F100");
        assert_eq!(xy_jog_line(0.0004, 1.0, 25.0).0, "$J=G91 G21 Y1.000 F25");
        assert_eq!(xy_jog_line(0.0, 0.0, 25.0).1, "");
    }

    /// Stopp beim X/Y antasten: keine Fahrt mehr, kein Nullpunkt
    #[test]
    fn stop_while_xy_probing_sets_nothing() {
        let (mut link, b) = setup([-5.0, 50.0, -10.0], [0.0; 3], Box::new(block));
        let (mut io, _) = pio(&link);
        link.probing.store(true, Ordering::SeqCst);
        let run = std::thread::spawn(move || {
            let mut o = xy("edge");
            o.search = 50.0;
            let mut s = Sides::default();
            xy_attempt(&mut io, &mut o, &mut s)
        });
        let t0 = Instant::now();
        while b.lines().len() < 2 {
            assert!(t0.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = link.poll(&en());
        link.stop().unwrap();
        let n_at_stop = b.lines().len();
        let (ok, text) = run.join().unwrap();
        assert!(!ok);
        assert_eq!(text, en().t("xyp.err.aborted"));
        std::thread::sleep(Duration::from_millis(500));
        let after: Vec<String> = b.lines()[n_at_stop..].to_vec();
        assert!(after.iter().all(|l| l.starts_with('<')), "{after:?}");
        assert!(!b.lines().iter().any(|l| l.starts_with("G10")));
        link.probing.store(false, Ordering::SeqCst);
    }

    /// The status comes late (Wi-Fi): "Idle" from before the move must neither end the waiting as failed nor as done
    #[test]
    fn late_status_does_not_end_the_waiting() {
        for cam in [false, true] {
            let (link, b) = setup([-150.0, -100.0, -30.0], [-160.0, -110.0, -28.0], Box::new(|_| false));
            let (io, _) = pio(&link);
            {
                let mut s = b.sim.lock().unwrap();
                s.speed = 1.0;
                s.quiet = Some(Instant::now() + Duration::from_millis(500));
            }
            assert!(io.send_and_wait("$J=G91 G21 X40.000 F1500", 10000.0, true).ok);
            assert!(if cam { wait_stopped(&io, 60000.0) } else { io.settled(60000.0) }, "{cam}");
            assert!((b.pos()[0] + 110.0).abs() < 0.01 && (io.mpos(0) + 110.0).abs() < 0.01, "{cam} {:?} {}", b.pos(), io.mpos(0));
        }
    }

    #[test]
    fn camera_drive_follows_the_rust_plan() {
        let (link, b) = setup([-150.0, -100.0, -30.0], [-160.0, -110.0, -28.0], Box::new(|_| false));
        let (io, out) = pio(&link);
        let c = CamIn { ox: 20.0, oy: -10.0, top_z: Some(-1.0), bed: (300.0, 200.0) };
        let s = io.snap();
        let plan = cam_plan(&c, s.mpos, s.wpos);
        assert!(cam_plan_safe(&plan, s.mpos[2]));
        assert!(cam_drive(&io, &c, &|_, _, _| Ok(())), "{:?}", out.lock().unwrap());
        assert_eq!(
            b.lines(),
            vec![plan["liftCmd"].as_str().unwrap(), plan["moveCmd"].as_str().unwrap(), "G21", "G10 L20 P0 X0 Y0"]
        );
        assert_eq!(plan["liftCmd"], "$J=G53 G21 Z-23.000 F1500");
        assert_eq!(plan["moveCmd"], "$J=G91 G21 X20.000 Y-10.000 F1500");
        let wco = b.wco();
        assert!((wco[0] + 130.0).abs() < 1e-6 && (wco[1] + 110.0).abs() < 1e-6, "{wco:?}");
        // ein Plan, der Z senken würde oder seitwärts Z fährt, wird nicht gefahren
        let mut bad = plan.clone();
        bad["liftTo"] = json!(-40.0);
        bad["liftCmd"] = json!("$J=G53 G21 Z-40.000 F1500");
        assert!(!cam_plan_safe(&bad, -30.0));
        let mut bad = plan.clone();
        bad["moveCmd"] = json!("$J=G91 G21 X1 Y1 Z-1 F1500");
        assert!(!cam_plan_safe(&bad, -30.0));
    }

    #[test]
    fn zero_home_then_xy_zero() {
        let (link, b) = setup([-150.0, -100.0, -30.0], [0.0; 3], Box::new(|_| false));
        let (io, _) = pio(&link);
        assert!(zero_home(&io, &|| false));
        assert_eq!(b.lines(), vec!["$H", "G10 L20 P0 X0 Y0"]);
        assert_eq!(b.wco(), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn wcs_select_and_restore_after_reset() {
        let (link, b) = setup([0.0; 3], [0.0; 3], Box::new(|_| false));
        let (io, out) = pio(&link);
        wcs_select(&io, "G55");
        assert_eq!(io.w.wcs(), ("G55".to_string(), "G55".to_string()));
        // Reset: GRBL steht wieder auf G54, die Wahl wird beim Abgleich wieder eingestellt
        link.reset().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(io.w.wcs().0, "");
        let io2 = pio(&link).0;
        assert!(wcs_sync(&io2, &|| false));
        assert_eq!(b.lines(), vec!["G55", "$G", "<0x18>", "$G", "G55", "$G"]);
        assert_eq!(io2.w.wcs().0, "G55");
        let log = out.lock().unwrap().clone();
        assert!(log.contains(&en().tv("wcs.selected", &[("w", "G55".into())])));
    }

    #[test]
    fn limits_refuse_a_way_outside() {
        let mut st = HashMap::new();
        for (k, v) in [("$130", "300"), ("$131", "200"), ("$132", "80"), ("$22", "1"), ("$23", "0"), ("$27", "1")] {
            st.insert(k.to_string(), v.to_string());
        }
        let h = LimitHere { settings: &st, mpos: [-10.0, -10.0, -5.0], wpos: [0.0, 0.0, 10.0], home_lost: false };
        let t = en();
        assert!(limits_for(&[[None, None, Some(-55.0)]], &h, &t).unwrap().is_empty());
        let e = limits_for(&[[None, None, Some(-90.0)]], &h, &t).unwrap_err();
        assert!(e.contains("Z"), "{e}");
        assert!(limits_for(&[[Some(5.0), None, None]], &h, &t).is_err());
        // nicht referenziert: nur ein Hinweis
        let h2 = LimitHere { home_lost: true, ..h };
        assert!(!limits_for(&[[None, None, Some(-55.0)]], &h2, &t).unwrap().is_empty());
        // Umriss eines Versuchs
        let mut o = xy("hole");
        o.search = 15.0;
        assert_eq!(xy_envelope(&o, [0.0, 0.0, 0.0]).len(), 4);
    }

    #[test]
    fn settings_like_the_app() {
        let s = ProbeSet::load(Some(&json!({ "plate": "12.5", "lift": 99, "travel": "x", "foo": 3 })));
        assert_eq!((s.get("plate"), s.get("lift"), s.get("travel")), (12.5, 30.0, 50.0));
        let back = ProbeSet::load(Some(&serde_json::from_str(&s.to_json()).unwrap()));
        assert_eq!(back, s);
        assert!(!s.to_json().contains("foo"));
        let x = XySet::load(Some(&json!({ "tip": 99, "kind": "hole", "vx": 5, "vy": 1e6 })));
        assert_eq!((x.tip, x.kind.as_str(), x.vx, x.vy, x.dir.as_str()), (25.0, "hole", 5.0, 0.0, "xp"));
    }
}
