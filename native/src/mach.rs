//! MASCHINE (GRBL-Familie) IM PROBESTÜCK: dieselbe Verbindung wie die App (machine.rs, serial.rs aus core/src),
//! nur der Teil von lib.rs, der dort an Tauri hängt, steht hier neu: Ereignisse kommen über einen Kanal statt `emit`.
//!
//! Sicherheitsregeln (wie in der App, siehe .claude/skills/machine-safety):
//! - Stopp tut immer etwas: mit Job `stop_job` (Vorschub-Halt, warten, Reset), ohne Job nach dem Zustand
//!   (`stop_plan_for` wie rules.rs: Run → Halt + Reset, Hold/Home → Reset, Jog → Jog abbrechen).
//! - Trennen und Schließen während eines Jobs halten vorher an (wie `close_slots` in lib.rs, bis 2,7 s).
//! - Nichts startet von selbst: ein Job läuft nur nach `start_job`, das nur der Start-Ablauf (run.rs) ruft.
//! - Ein gestoppter Ablauf bleibt gestoppt: jeder Stopp, Reset, jedes Trennen und Schließen zählt `stops` hoch
//!   (stopSignal.ts der App); ein Start, der seitdem noch vorbereitet wurde, sendet nichts mehr.
//! - Software ist kein Not-Aus.
//!
//! Marlin, Ruida und K40 (B5): dieselben Verbindungen wie die App (marlin.rs, ruida.rs, k40.rs, usb_k40.rs über
//! protos.rs). Sie melden dieselben Ereignisse; GRBL-Echtzeit-Bytes bekommen sie nie roh (ihre Module übersetzen).
//! Stopp ohne Job: die App schickt dann an Marlin/Ruida/K40 nichts – das Probestück hält trotzdem an (Marlin M410 + M5,
//! Ruida Stopp D8 01, K40 „I“), weil Stopp immer etwas tun muss (Fahrt, Referenzfahrt). Ruida/K40 verbinden im eigenen
//! Faden (die Steuerung wird erst gefragt, ob sie antwortet); ein Stopp oder Trennen solange verwirft die Verbindung.
use crate::machine::{Emit, Machine, RT_HOLD, RT_JOG_CANCEL, RT_RESET, RT_RESUME};
use crate::protos::{self, Conn, ConnOpts, STOP_WAIT};
use crate::probeio::Watch;
use crate::jsmath::{js_num, to_fixed};
use crate::serial;
use crate::texts::Texts;
use serde_json::Value;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Passwörter, die grblHAL als Nummer führt (WLAN, WebUI) – nie offen in die Konsole (SECRET_SETTINGS in machine.ts)
pub const SECRET_SETTINGS: [&str; 4] = ["$75", "$77", "$330", "$331"];

/// WLAN-Passwörter in Board-Antworten verdecken (maskSecrets in machine.ts):
/// /^(\s*\$?[^=]*(?:PWD|Password|Passwort|Pass)\s*=\s*)(\S.*)$/i → erster Teil + „••••••••“
pub fn mask_secrets(line: &str) -> String {
    let Some(eq) = line.find('=') else { return line.to_string() };
    let head = line[..eq].trim_end().to_lowercase();
    if !["pwd", "password", "passwort", "pass"].iter().any(|w| head.ends_with(w)) {
        return line.to_string();
    }
    let rest = &line[eq + 1..];
    let lead = rest.len() - rest.trim_start().len();
    if rest.trim_start().is_empty() || rest.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return line.to_string();
    }
    format!("{}{}••••••••", &line[..=eq], &rest[..lead])
}

/// Eingetippte oder in einem Makro stehende Zeile für die Konsole: Passwörter verdeckt (`$54=…`, `$Sta/Password=…`,
/// `[ESP101]…`, `[ESP401]P=54 T=S V=…`, `pwd=…`)
pub fn mask_typed(line: &str) -> String {
    let t = line.trim();
    let up = t.to_ascii_uppercase();
    if ["[ESP101]", "[ESP106]", "[ESP401]", "[ESP550]", "[ESP555]"].iter().any(|c| up.starts_with(c)) && t.len() > 8 {
        return format!("{}••••••••", &t[..8]);
    }
    if let Some(i) = up.find("PWD=") {
        return format!("{}••••••••", &t[..i + 4]);
    }
    if let Some((k, v)) = t.split_once('=') {
        let k2 = k.trim().to_ascii_lowercase();
        let named = ["password", "passwort", "pass", "psk"].iter().any(|w| k2.ends_with(w));
        if !v.trim().is_empty() && k2.starts_with('$') && (named || SECRET_SETTINGS.contains(&k2.as_str()) || ["$52", "$54"].contains(&k2.as_str())) {
            return format!("{k}=••••••••");
        }
    }
    line.to_string()
}

/// Schaltet diese Zeile Spindel, Laser oder Brenner ein (Some(true)) oder aus (Some(false))? Das letzte Wort zählt
pub fn tool_switch(line: &str) -> Option<bool> {
    m_switch(line, [3.0, 4.0], 5.0)
}
/// dasselbe für Nebel und Kühlmittel (auch der Umrichter an diesem Ausgang)
pub fn coolant_switch(line: &str) -> Option<bool> {
    m_switch(line, [7.0, 8.0], 9.0)
}
fn m_switch(line: &str, on: [f64; 2], off: f64) -> Option<bool> {
    let up = line.trim().to_ascii_uppercase();
    if up.starts_with(['$', '[']) {
        return None;
    }
    let code: String = up.split(['(', ';']).next().unwrap_or("").chars().filter(|c| !c.is_whitespace()).collect();
    let (b, mut out) = (code.as_bytes(), None);
    for i in 0..b.len() {
        if b[i] == b'M' {
            let n: String = code[i + 1..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            match n.parse::<f64>() {
                Ok(v) if on.contains(&v) => out = Some(true),
                // M2 und M30 beenden ein Programm und schalten alles aus
                Ok(v) if v == off || v == 2.0 || v == 30.0 => out = Some(false),
                _ => {}
            }
        }
    }
    out
}

/// Vor dem Trennen im Stillstand: was noch an ist, geht aus. `acc` = Zubehör laut Steuerung („S“/„C“ Spindel oder Laser,
/// „F“/„M“ Kühlung, None = unbekannt), `by_hand` = von Hand eingeschaltet. Der Umrichter am Kühlmittel-Ausgang läuft über
/// „F“, darum M9 vor M5
pub fn off_for_close(acc: Option<&str>, by_hand: bool) -> Vec<&'static str> {
    let has = |c: [char; 2]| acc.is_some_and(|a| a.contains(c));
    let mut out = vec![];
    if has(['F', 'M']) {
        out.push("M9");
    }
    if by_hand || has(['S', 'C']) {
        out.push("M5");
    }
    out
}

/// was der Stopp-Knopf ohne Job schickt (stop_plan_for in core/src/rules.rs / src/stopPlan.ts)
pub fn stop_plan_for(state: &str) -> &'static str {
    match state.split(':').next().unwrap_or("") {
        "Run" => "hold-reset",
        "Hold" => "reset",
        "Jog" => "jog-cancel",
        "Home" => "reset",
        _ => "none",
    }
}

/// Halt, abbremsen lassen, dann Reset – im eigenen Faden, damit niemand darauf wartet. Eigenes Stück, weil auch ein Wächter
/// ohne Fenster anhalten können muss (framelight.rs)
#[derive(Clone)]
pub struct Brake {
    m: Machine,
    state: Arc<Mutex<String>>,
    braking: Arc<AtomicBool>,
    stops: Arc<AtomicU64>,
}

impl Brake {
    /// `min_ms`: so lange mindestens warten – für eine Fahrt, die noch kein Statusbericht zeigt
    fn begin(self, min_ms: f64) -> Result<(), String> {
        if min_ms > 0.0 {
            self.m.realtime(RT_JOG_CANCEL)?;
        }
        self.m.realtime(RT_HOLD)?;
        self.braking.store(true, Ordering::SeqCst);
        std::thread::spawn(move || {
            let t0 = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(50));
                let s = self.state.lock().map(|s| s.clone()).unwrap_or_default();
                let ms = t0.elapsed().as_millis() as f64;
                if ms >= min_ms && hold_settled(&s, ms, 3000.0) {
                    break;
                }
            }
            let _ = self.m.realtime(RT_RESET);
            self.braking.store(false, Ordering::SeqCst);
        });
        Ok(())
    }

    /// Notbremse eines Ablaufs: zählt als Stopp (nichts geht mehr hinaus) und hält an, egal was der letzte Bericht sagt
    pub fn stop(self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let _ = self.begin(500.0); // Verbindung weg: nichts mehr anzuhalten
    }
}

/// Zeile, die die Maschine fahren lässt (G0/G1/G2/G3 mit Achse, G28/G30): GRBL meldet „Run“ erst mit dem nächsten
/// Zustandsbericht – bis dahin steht dort noch „Idle“
pub fn moving_line(line: &str) -> bool {
    let t = line.trim().to_ascii_uppercase();
    if t.starts_with('$') || t.starts_with('[') {
        return false;
    }
    let code = t.split(['(', ';']).next().unwrap_or("");
    // Nullpunkt setzen und Werkzeuglänge nennen Achsen, fahren aber nicht
    if ["G10", "G92", "G43"].iter().any(|g| code.contains(g)) {
        return false;
    }
    code.contains(['X', 'Y', 'Z', 'A', 'B', 'C']) || code.contains("G28") || code.contains("G30")
}

/// Stopp ohne Job: wie `stop_plan_for`, aber eine eben geschickte Fahrt, die noch kein Zustandsbericht als „Run“ zeigt,
/// zählt als fahrend (Halt, dann Reset) – sonst ginge nur der Jog-Abbruch hinaus, und ein G0 fährt weiter.
/// `sent_ms`: wie lange die letzte Fahrzeile her ist; `report_ms`: wie lange danach der letzte Bericht kam (None = keiner)
pub fn stop_plan_now(state: &str, sent_ms: Option<f64>, report_ms: Option<f64>) -> &'static str {
    let plan = stop_plan_for(state);
    let head = state.split(':').next().unwrap_or("");
    let fresh = sent_ms.is_some_and(|ms| ms < 3000.0) && report_ms.is_none_or(|r| r < 400.0);
    // zweiter Stopp, während sie noch bremst (Hold:1): zu Ende bremsen lassen – ein Reset jetzt kostete die Position
    if (plan == "none" && fresh && matches!(head, "" | "Idle")) || state == "Hold:1" { "hold-reset" } else { plan }
}

/// nach dem Vorschub-Halt: steht die Maschine (oder ist die Wartezeit um)? (hold_settled in rules.rs)
pub fn hold_settled(state: &str, waited_ms: f64, max_ms: f64) -> bool {
    state == "Hold:0" || (!state.starts_with("Hold") && !state.starts_with("Run")) || waited_ms >= max_ms
}

/// Stopp beim Antasten: steht die Maschine (Leerlauf, Halt fertig, Alarm, Tür) oder ist die Wartezeit um? Anders als
/// `hold_settled` zählt „Jog“ hier als „fährt noch“ (der Halt bricht einen Jog ab, die Achse bremst noch)
pub fn probe_stop_settled(state: &str, waited_ms: f64, max_ms: f64) -> bool {
    let head = state.split(':').next().unwrap_or("");
    state == "Hold:0" || matches!(head, "Idle" | "Alarm" | "Door" | "Sleep") || waited_ms >= max_ms
}

/// Referenzfahrt wie `homeState` in src/machine.ts: nach einem Alarm ist die Lage unsicher, bis wieder referenziert ist
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Home {
    #[default]
    Unknown,
    Pending,
    Homed,
    Lost,
}

/// nächster Stand nach einem Statusbericht (Kopf des Zustands, Firmware ohne Version)
pub fn next_home(prev: Home, state: &str, firmware: &str) -> Home {
    match state.split(':').next().unwrap_or("") {
        "Alarm" => Home::Lost,
        // FluidNC meldet „Home“: auch eine Fahrt, die nicht von hier kam, zählt – nach einem Alarm aber nicht
        "Home" if prev == Home::Unknown && firmware == "FluidNC" => Home::Pending,
        "Idle" if prev == Home::Pending => Home::Homed,
        _ => prev,
    }
}

/// `$H` (alle Achsen) geschickt? (noteHomeCommand in src/machine.ts: /^\s*\$H\s*$/i)
fn is_home_command(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("$H")
}

/// Zustand wie die App ihn zeigt: "Hold:0", "Idle" …
fn state_text(v: &Value) -> String {
    let s = v["state"].as_str().unwrap_or("");
    match v["sub"].as_i64() {
        Some(n) => format!("{s}:{n}"),
        None => s.to_string(),
    }
}

fn xyz(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// eine Nachricht der Steuerung
pub struct Ev {
    pub name: String,
    pub v: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobState {
    pub acked: usize,
    pub total: usize,
    pub paused: bool,
    /// so viele Zeilen sind schon gesendet (Grenze für das Ändern eines laufenden Jobs, simedit.rs)
    pub sent: usize,
    /// der Job wird gerade angehalten
    pub stopping: bool,
    /// Job läuft von der SD-Karte des Boards (nichts mehr änderbar)
    pub card: bool,
    /// … und lief schon, als wir verbunden haben (nicht von hier gestartet)
    pub found: bool,
}

/// Nullpunkt vor dem letzten Setzen (zum Zurücknehmen): welche Achsen gesetzt wurden und WCO (MPos − WPos) davor.
/// Gilt nur für diese Verbindung; beim Trennen weg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZeroUndo {
    pub axes: [bool; 3],
    pub wco: [f64; 3],
}

impl ZeroUndo {
    /// Befehle, die den alten Nullpunkt wieder herstellen: an der jetzigen Stelle die Lage setzen, die mit dem alten
    /// Nullpunkt gilt (MPos − alte WCO). Fährt nichts. G21 davor, weil die Lage in mm gemeldet wird
    pub fn commands(&self, mpos: [f64; 3]) -> Vec<String> {
        let mut c = String::from("G10 L20 P0");
        for (i, a) in ["X", "Y", "Z"].iter().enumerate() {
            if self.axes[i] {
                let v = mpos[i] - self.wco[i];
                c.push_str(&format!(" {a}{}", crate::jsmath::to_fixed(if v.abs() < 0.0005 { 0.0 } else { v }, 3)));
            }
        }
        vec!["G21".into(), c]
    }
}

/// die Verbindung und was zuletzt von ihr kam
pub struct Link {
    conn: Option<Conn>,
    /// Ruida/K40 werden im eigenen Faden verbunden: (Antwort, Ziel, Stopp-Zähler beim Anfang)
    connecting: Option<(Receiver<Result<Conn, String>>, String, u64)>,
    /// Ruida/K40 melden keinen Job-Zustand nach außen: seit `start_job` bis „Job fertig“ läuft einer
    ext_job: Cell<bool>,
    /// zuletzt an Ruida/K40 gegebene Werte (syncRuidaOptions)
    opts: Option<ConnOpts>,
    pub target: String,
    /// Kennung dieser Maschine für die Handy-Ansicht (remote.rs); je Maschine eine andere (slots.rs)
    pub id: String,
    tx: Sender<Ev>,
    rx: Receiver<Ev>,
    /// Zustand für den Stopp ohne Job (wird im Lese-Faden der Verbindung gesetzt)
    shared_state: Arc<Mutex<String>>,
    pub state: String,
    pub mpos: Option<[f64; 3]>,
    pub wpos: Option<[f64; 3]>,
    /// alter Nullpunkt vor dem letzten „XY=0“, „Z=0“ oder „Auftrag hier“ (Nullpunkt zurück)
    pub zero_undo: Option<ZeroUndo>,
    pub feed: Option<f64>,
    pub spindle: Option<f64>,
    pub firmware: Option<String>,
    pub alarm: Option<i64>,
    pub job: Option<JobState>,
    pub last_status: Option<Instant>,
    /// Einstellungen der Steuerung ($$), wie gemeldet ("$130" → "300.000"); beim Verbinden leer
    pub settings: HashMap<String, String>,
    /// `$$` vom Start-Ablauf unterwegs: (Nummer der Zeile, Antwort da?). Solange kommen die Einstellungen nicht in die
    /// Konsole (wie sendAndWait("$$", …, quiet) in der App)
    read: Option<(u64, bool)>,
    /// Referenzfahrt (für die Maschinengrenzen)
    home: Cell<Home>,
    /// so oft wurde gestoppt, zurückgesetzt, getrennt oder geschlossen (geteilt mit den Abläufen in probeio.rs)
    stops: Arc<AtomicU64>,
    /// was die Abläufe (Antasten, Nullpunkte) im eigenen Faden mitlesen: Status, Antworten, Wächter (probeio.rs)
    pub watch: Arc<Watch>,
    /// ein Antast-Ablauf läuft: Stopp hält dann immer an und setzt danach zurück (Halt, Jog-Abbruch, Reset)
    pub probing: Arc<AtomicBool>,
    /// zuletzt beendeter Job: (bestätigte Zeilen, alle) – für die Anzeige danach
    pub last_done: Option<(usize, usize)>,
    /// der zuletzt beendete Job wurde abgebrochen (Fortsetzen schlägt dann die Zeile davor vor)
    pub last_aborted: bool,
    /// so viele M3/M4 hat das Board in diesem Job abgelehnt (Laser/Spindel ging dort nicht an; platejob.rs)
    pub refused_on: usize,
    /// der Job steht an einem Werkzeugwechsel (M6/M0/M1; machine-job-toolchange): Hinweis, Werkzeug, M6? – tcio.rs holt ihn
    pub tool_change: Option<(String, Option<u32>, bool)>,
    /// letzter Halt (M6/M0/M1), den der Job erreicht hat: Nummer der gesendeten Zeile, bleibt nach dem Job stehen. Davor
    /// ist alles gefahren (gemeldet wird er erst im Stillstand) – „Fortsetzen“ geht nie davor zurück (Issue #26)
    pub change_at: Option<usize>,
    /// Achsen A–C aus dem letzten Statusbericht ({"names","mpos","wpos"} oder null)
    pub ext: Value,
    /// Overrides Vorschub, Eilgang, Spindel in % (machine.status.ov; beim Verbinden 100/100/100)
    pub ov: [f64; 3],
    /// so oft hat sich die Steuerung gemeldet (Willkommen nach Start oder Reset)
    pub welcomes: u64,
    /// so oft ist ein Job wirklich fertig geworden (nicht abgebrochen, kein Prüflauf) – für Makros nach dem Job
    pub finished: u64,
    /// gerade ist ein echter Job ohne Fehler fertig geworden (okwin.rs nimmt es sich)
    pub ok_job: bool,
    /// einzeln gefragte Einstellungen (`$32` an der Konsole): Antwort zeigen, 10 s lang, einmal (echoSettingReply)
    asked: std::cell::RefCell<HashMap<String, Instant>>,
    /// Board-Infos aus $I (machine.info); `info_new` = seit dem letzten Speichern etwas erkannt (boardinfo.rs)
    pub info: crate::boardinfo::BoardInfo,
    pub info_new: bool,
    /// wann `$I` still gefragt wird (requestInfo: 150 ms nach der Startmeldung, 2,5 s nach dem Verbinden); einmal je Verbindung
    info_due: Option<Instant>,
    info_asked: bool,
    /// Steuerung meldet Zoll ($13=1): Warnung schon gesagt (warnInchReports), bleibt über ein neues `$$` hinweg
    inches: bool,
    /// ein Prüf-Lauf ($C, chkrun.rs) ist unterwegs: kein Job – zählt nicht als gestartet oder fertig
    pub checking: bool,
    /// der laufende oder letzte Job ist ein Probelauf (dryrun.rs): er zählt nirgends mit
    pub dry: bool,
    /// wo der abgebrochene Job stehen blieb (Werkstück-Koordinaten, mm); None = unbekannt
    pub stopped_at: Option<[f64; 3]>,
    /// die erste Lage nach dem Anhalten kommt noch
    stop_due: bool,
    /// Ende eines Prüf-Laufs (machine-job-done mit "check"); chkrun.rs holt es
    pub check_done: Option<Value>,
    /// das Ende des letzten Jobs ist angekommen (Some(abgebrochen)), seitdem lief keiner: ein Fortschritt, der erst jetzt
    /// eintrifft, gehört noch zu ihm (`late_progress`)
    pub(crate) ended: Option<bool>,
    /// zuletzt Pause gedrückt / zuletzt eine Handzeile in der Job-Pause geschickt (Handzeilen und Weiter in der Pause)
    pause_at: Cell<Option<Instant>>,
    hand_at: Cell<Option<Instant>>,
    /// zuletzt eine Fahrzeile von Hand geschickt (G0 „zum Nullpunkt“, Makro …): für den Stopp vor dem nächsten Bericht
    moved_at: Cell<Option<Instant>>,
    /// Spindel, Laser oder Brenner von Hand eingeschaltet (Knopf, Konsole): beim Trennen geht das wieder aus
    tool_on: Cell<bool>,
    /// Stopp ohne Job: die Maschine bremst, gleich kommt der Reset – bis dahin geht kein „Weiter“ hinaus
    braking: Arc<AtomicBool>,
}

impl Default for Link {
    fn default() -> Self {
        let (tx, rx) = channel();
        Link {
            conn: None,
            connecting: None,
            ext_job: Cell::new(false),
            opts: None,
            target: String::new(),
            id: crate::phonewin::ID.into(),
            tx,
            rx,
            shared_state: Arc::new(Mutex::new(String::new())),
            state: String::new(),
            mpos: None,
            wpos: None,
            feed: None,
            spindle: None,
            firmware: None,
            alarm: None,
            job: None,
            last_status: None,
            settings: HashMap::new(),
            read: None,
            home: Cell::new(Home::Unknown),
            stops: Arc::new(AtomicU64::new(0)),
            watch: Arc::new(Watch::default()),
            probing: Arc::new(AtomicBool::new(false)),
            last_done: None,
            last_aborted: false,
            refused_on: 0,
            tool_change: None,
            change_at: None,
            ext: Value::Null,
            ov: [100.0; 3],
            welcomes: 0,
            finished: 0,
            ok_job: false,
            asked: Default::default(),
            info: Default::default(),
            info_new: false,
            info_due: None,
            info_asked: false,
            inches: false,
            zero_undo: None,
            checking: false,
            dry: false,
            stopped_at: None,
            stop_due: false,
            check_done: None,
            ended: None,
            pause_at: Cell::new(None),
            hand_at: Cell::new(None),
            moved_at: Cell::new(None),
            tool_on: Cell::new(false),
            braking: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Link {
    pub fn ports() -> Vec<serial::PortEntry> {
        serial::list_ports()
    }

    pub fn connected(&self) -> bool {
        self.conn.as_ref().is_some_and(|m| m.is_alive())
    }

    /// Ruida/K40 werden gerade verbunden (die Steuerung wird gefragt)
    pub fn connecting(&self) -> bool {
        self.connecting.is_some()
    }

    /// Protokoll der Verbindung ("grbl", "marlin", "ruida", "k40"); "" ohne Verbindung
    pub fn protocol(&self) -> &'static str {
        self.conn.as_ref().filter(|c| c.is_alive()).map_or("", |c| c.protocol())
    }

    /// GRBL-Familie verbunden (Echtzeit-Bytes, `$$`, Antasten, Koordinatensysteme)
    /// vor dem Setzen eines Nullpunkts (G10 L20 P0) den alten merken; ohne bekannte Lage, bei Zoll oder nicht-GRBL: nichts
    pub fn note_zero(&mut self, axes: [bool; 3]) {
        self.zero_undo = match (self.mpos, self.wpos) {
            (Some(m), Some(w)) if self.is_grbl() && !self.inches => Some(ZeroUndo { axes, wco: [m[0] - w[0], m[1] - w[1], m[2] - w[2]] }),
            _ => None,
        };
    }

    pub fn is_grbl(&self) -> bool {
        self.protocol() == "grbl"
    }

    pub fn has_job(&self) -> bool {
        match self.conn.as_ref() {
            // Prüf-Lauf: auch solange die Steuerung erst in den Prüfmodus schaltet
            Some(c) => self.checking || c.own_job().unwrap_or_else(|| self.ext_job.get() || self.job.is_some()),
            None => false,
        }
    }

    /// Ein Fortschritt, der erst nach dem Ende seines Jobs ankommt: die Steuerung meldet beides aus zwei Fäden, bei Stopp,
    /// Alarm und Prüf-Lauf kann das Ende überholen. Ohne diese Frage bliebe der Job stehen, und kein neuer ginge mehr
    fn late_progress(&self) -> bool {
        self.job.is_none() && self.ended.is_some() && self.conn.as_ref().and_then(|c| c.own_job()) == Some(false)
    }

    /// Anschluss, der belegt ist: verbunden oder gerade beim Verbinden (slots.rs: nie zweimal derselbe)
    pub fn taken(&self) -> Option<&str> {
        match &self.connecting {
            Some((_, t, _)) => Some(t),
            None => self.connected().then_some(self.target.as_str()),
        }
    }

    /// Tut die Maschine etwas, das man vor dem Trennen oder Beenden anhalten muss? (Job, auch pausiert; jede Fahrt)
    pub fn working(&self) -> bool {
        let h = self.state.split(':').next().unwrap_or("");
        self.connected() && (self.has_job() || self.job.is_some() || self.probing.load(Ordering::SeqCst) || self.homing() || matches!(h, "Run" | "Jog" | "Home" | "Hold"))
    }

    /// die Steuerung meldet Positionen in Zoll ($13=1)
    pub fn inches(&self) -> bool {
        self.inches
    }

    /// Läuft gerade eine Referenzfahrt? Auch bei klassischem GRBL, das währenddessen schweigt: dort bleibt der letzte
    /// Zustand („Idle“) stehen, bis die Antwort auf `$H` kommt (probeio.rs)
    pub fn homing(&self) -> bool {
        matches!(self.conn, Some(Conn::Grbl(_))) && self.connected() && self.watch.homing()
    }

    /// Zustand für Stopp und Trennen: „Home“, solange eine Referenzfahrt läuft, sonst der zuletzt gemeldete
    fn motion_state(&self) -> String {
        if self.homing() {
            return "Home".into();
        }
        self.shared_state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Stand des Stopp-Zählers (stopCount in der App)
    pub fn stops(&self) -> u64 {
        self.stops.load(Ordering::SeqCst)
    }

    /// der Zähler selbst (für Abläufe im eigenen Faden: ein Stopp seit ihrem Anfang beendet sie)
    pub fn stop_counter(&self) -> Arc<AtomicU64> {
        self.stops.clone()
    }

    /// Bremse für einen Ablauf im eigenen Faden (nur GRBL-Familie)
    pub fn brake(&self) -> Option<Brake> {
        Some(Brake { m: self.handle()?, state: self.shared_state.clone(), braking: self.braking.clone(), stops: self.stops.clone() })
    }

    /// Stopp gedrückt, sie bremst noch und der Reset kommt gleich: jetzt nichts Neues losfahren
    pub fn is_braking(&self) -> bool {
        self.braking.load(Ordering::SeqCst)
    }

    /// die Verbindung für einen Ablauf im eigenen Faden (probeio.rs); None ohne Verbindung
    pub fn handle(&self) -> Option<Machine> {
        match self.conn.as_ref().filter(|m| m.is_alive()) {
            Some(Conn::Grbl(m)) => Some(m.clone()),
            _ => None,
        }
    }

    /// dieselbe Verbindung für jede Steuerung (Rahmen bei Marlin, Ruida und K40)
    pub fn any_handle(&self) -> Option<Conn> {
        self.conn.as_ref().filter(|c| c.is_alive()).cloned()
    }

    /// `$H` ging an der Konsole vorbei hinaus (Nullfahrt in probeio.rs): Referenzfahrt läuft
    pub fn note_home(&self) {
        self.home.set(Home::Pending);
    }

    /// vor allem anderen in Stopp, Reset, Trennen, Schließen (noteStop in der App)
    fn note_stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }

    /// Stand der Referenzfahrt (homeState der App)
    pub fn home_state(&self) -> Home {
        self.home.get()
    }

    /// Lage nach einem Alarm unsicher (homeState "lost")
    pub fn home_lost(&self) -> bool {
        self.home.get() == Home::Lost
    }

    fn emitter(&self, repaint: Arc<dyn Fn() + Send + Sync>) -> Emit {
        let tx = self.tx.clone();
        let st = self.shared_state.clone();
        let watch = self.watch.clone();
        let id = self.id.clone();
        Arc::new(move |name: &str, json: String| {
            let v: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
            watch.on_event(name, &v);
            // Handy-Ansicht (remote.rs): sieht jedes Ereignis, wie im emitter von lib.rs
            crate::remote::note(&id, name, &v);
            if name == "machine-status" {
                if let Ok(mut s) = st.lock() {
                    *s = state_text(&v);
                }
            }
            let _ = tx.send(Ev { name: name.to_string(), v });
            repaint();
        })
    }

    /// alte Verbindung sicher beenden, alles Gemeldete vergessen
    fn fresh(&mut self, repaint: Arc<dyn Fn() + Send + Sync>) -> Emit {
        self.close();
        // neuer Kanal: späte Nachrichten der alten Verbindung (z. B. „getrennt“) treffen die neue nicht
        let (tx, rx) = channel();
        (self.tx, self.rx) = (tx, rx);
        self.shared_state = Arc::new(Mutex::new(String::new()));
        self.watch = Arc::new(Watch::default());
        self.tool_on.set(false);
        (self.mpos, self.wpos, self.feed, self.spindle, self.firmware, self.alarm, self.last_status) = (None, None, None, None, None, None, None);
        (self.read, self.ext) = (None, Value::Null);
        // wo ein Job abbrach, bleibt bekannt (die Verbindung riss ab, jetzt geht es weiter)
        if !self.last_aborted {
            self.last_done = None;
        }
        self.ov = [100.0; 3];
        self.settings.clear();
        self.home.set(Home::Unknown);
        self.ext_job.set(false);
        self.opts = None;
        (self.info, self.info_new, self.info_due, self.info_asked) = (Default::default(), false, None, false);
        (self.inches, self.checking, self.check_done, self.dry) = (false, false, None, false);
        self.ended = None;
        (self.pause_at, self.hand_at, self.moved_at) = (Cell::new(None), Cell::new(None), Cell::new(None));
        self.emitter(repaint)
    }

    /// Für Tests: eine Meldung, als käme sie von der Steuerung
    #[cfg(test)]
    pub fn tell(&self, name: &str, json: &str) {
        self.emitter(Arc::new(|| {}))(name, json.into());
    }

    /// Für Tests: ein simuliertes Board statt eines Ports
    #[cfg(test)]
    pub fn attach(&mut self, reader: Box<dyn std::io::Read + Send>, writer: Box<dyn std::io::Write + Send>) {
        let emit = self.fresh(Arc::new(|| {}));
        let m = Machine::start(reader, writer, emit);
        self.watch.attach(m.clone());
        self.conn = Some(Conn::Grbl(m));
        self.target = "test".into();
    }

    /// Für Tests: eine andere Steuerung (fakeproto.rs) – gebaut mit dem Emitter dieser Verbindung
    #[cfg(test)]
    pub fn attach_with(&mut self, make: impl FnOnce(Emit) -> Conn) {
        let emit = self.fresh(Arc::new(|| {}));
        self.conn = Some(make(emit));
        self.target = "test".into();
    }

    /// Für Tests: Verbinden im eigenen Faden wie bei Ruida/K40 (`open` läuft dort)
    #[cfg(test)]
    pub fn attach_later(&mut self, open: impl FnOnce(Emit) -> Result<Conn, String> + Send + 'static) {
        let emit = self.fresh(Arc::new(|| {}));
        self.spawn_connect("test".into(), emit, open);
    }

    /// verbinden: USB-Port oder "tcp://host:port" (WLAN/Netz). Eine alte Verbindung wird vorher sicher beendet.
    pub fn connect(&mut self, target: &str, baud: u32, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<(), String> {
        // an diesem Anschluss sendet gerade der Plotter-Bereich (wie connect in core/src/lib.rs)
        if crate::plotsend::busy_port().as_deref() == Some(target) {
            return Err("already-connected".into());
        }
        let emit = self.fresh(repaint);
        let m = match target.strip_prefix("tcp://") {
            Some(addr) => serial::open_machine_tcp(addr, emit)?,
            None => serial::open_machine(target, baud, emit)?,
        };
        self.watch.attach(m.clone());
        self.conn = Some(Conn::Grbl(m));
        self.target = target.to_string();
        // manche Boards melden sich nicht von selbst (oder liefen schon) -> nachfragen
        self.info_due = Some(Instant::now() + std::time::Duration::from_millis(crate::boardinfo::ASK_AFTER_MS as u64));
        Ok(())
    }

    /// Marlin-Maschine verbinden (marlin_connect in lib.rs); laser = bei Pause Laser aus
    pub fn connect_marlin(&mut self, port: &str, baud: u32, laser: bool, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<(), String> {
        if crate::plotsend::busy_port().as_deref() == Some(port) {
            return Err("already-connected".into());
        }
        let emit = self.fresh(repaint);
        let m = serial::open_marlin(port, baud, laser, emit)?;
        self.conn = Some(Conn::Marlin(m));
        self.target = port.to_string();
        Ok(())
    }

    /// Ruida verbinden (ruida_connect in lib.rs): IP-Adresse (UDP) oder USB-Port. Läuft im eigenen Faden – `poll`
    /// holt das Ergebnis. 150 ms warten, falls eine alte Verbindung den Port noch hält (wie lib.rs).
    pub fn connect_ruida(&mut self, target: &str, o: &ConnOpts, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<(), String> {
        let key = target.trim().to_string();
        if crate::plotsend::busy_port().as_deref() == Some(key.as_str()) {
            return Err("already-connected".into());
        }
        let opt = protos::rd_options(o);
        let emit = self.fresh(repaint);
        self.opts = Some(o.clone());
        let t = key.clone();
        self.spawn_connect(key, emit, move |emit| {
            std::thread::sleep(Duration::from_millis(150));
            let link: Box<dyn crate::ruida::Link> = if protos::ruida_is_port(&t) {
                Box::new(serial::open_ruida(t.trim())?)
            } else {
                Box::new(crate::ruida::UdpLink::open(t.trim())?)
            };
            crate::ruida::Ruida::start(link, opt, emit).map(Conn::Ruida)
        });
        Ok(())
    }

    /// K40 mit Original-Board verbinden (k40_connect in lib.rs; Ziel "k40:<Nummer>"). Läuft im eigenen Faden.
    pub fn connect_k40(&mut self, index: usize, o: &ConnOpts, repaint: Arc<dyn Fn() + Send + Sync>) -> Result<(), String> {
        let opt = protos::k40_options(o);
        let emit = self.fresh(repaint);
        self.opts = Some(o.clone());
        self.spawn_connect(format!("k40:{index}"), emit, move |emit| {
            std::thread::sleep(Duration::from_millis(150));
            let usb = crate::usb_k40::open(index)?;
            crate::k40::K40::start(Box::new(usb), opt, emit).map(Conn::K40)
        });
        Ok(())
    }

    /// Verbinden im eigenen Faden; kommt die Antwort erst, wenn niemand mehr wartet, wird die Verbindung beendet
    fn spawn_connect(&mut self, target: String, emit: Emit, open: impl FnOnce(Emit) -> Result<Conn, String> + Send + 'static) {
        let (tx, rx) = channel();
        self.connecting = Some((rx, target, self.stops()));
        std::thread::spawn(move || {
            if let Err(std::sync::mpsc::SendError(Ok(c))) = tx.send(open(emit)) {
                c.shutdown();
            }
        });
    }

    /// Ruida/K40: Bettgröße, Nullpunkt, S-Max an die Verbindung geben, wenn sie sich geändert haben (syncRuidaOptions
    /// vor jedem Job-Start in der App)
    pub fn sync_options(&mut self, o: &ConnOpts) {
        if self.opts.as_ref() == Some(o) {
            return;
        }
        match self.conn.as_ref().filter(|c| c.is_alive()) {
            Some(Conn::Ruida(r)) => {
                // ruida_set_options: der Schlüssel bleibt der, den die Steuerung beim Verbinden angenommen hat
                r.set_options(protos::rd_options(&ConnOpts { magic: 0, ..o.clone() }));
            }
            Some(Conn::K40(k)) => k.set_options(protos::k40_options(o)),
            _ => return,
        }
        self.opts = Some(o.clone());
    }

    /// Verbindung beenden; läuft ein Job, vorher anhalten (Vorschub-Halt, dann Reset) – das Warten läuft nebenher
    pub fn close(&mut self) {
        self.note_stop();
        // ein Verbinden, das noch läuft, wird verworfen (spawn_connect beendet die Verbindung, wenn sie noch kommt)
        self.connecting = None;
        let wait = self.halt_for_close();
        self.ext_job.set(false);
        if let Some(m) = self.conn.take() {
            if wait.is_zero() {
                m.shutdown();
            } else {
                std::thread::spawn(move || {
                    std::thread::sleep(wait);
                    m.shutdown();
                });
            }
        }
        self.job = None;
        // ein wartender Werkzeugwechsel gehört zu diesem Job: ohne ihn ließe er sich nach dem Verbinden noch „beginnen“
        self.tool_change = None;
        self.state.clear();
        (self.mpos, self.wpos, self.feed, self.spindle, self.firmware, self.alarm) = (None, None, None, None, None, None);
        self.read = None;
        self.ext = Value::Null;
        self.zero_undo = None;
    }

    /// Vor dem Trennen alles anhalten: einen Job (stop_for_close), sonst jede Fahrt (Halt, dann Reset – wie der Stopp-Knopf).
    /// Ergebnis: so lange muss die Verbindung noch offen bleiben. Steht die Maschine, wird nichts geschickt
    fn halt_for_close(&self) -> Duration {
        let Some(c) = self.conn.as_ref().filter(|c| c.is_alive()) else { return Duration::ZERO };
        let wait = c.stop_for_close();
        if !wait.is_zero() {
            return wait;
        }
        let state = self.motion_state();
        let ms = match state.split(':').next().unwrap_or("") {
            // Halt, abbremsen lassen (höchstens 3 s), Reset
            _ if matches!(c, Conn::Grbl(_)) && (self.probing.load(Ordering::SeqCst) || self.checking) => 3200,
            // Marlin: der Stopp gilt erst, wenn das Board ihn bestätigt hat (`shut` wartet dann nicht länger)
            "Run" if matches!(c, Conn::Marlin(_)) => STOP_WAIT.as_millis() as u64,
            _ if matches!(c, Conn::Marlin(_)) && self.tool_on.get() => STOP_WAIT.as_millis() as u64,
            // fährt, auch wenn der letzte Bericht noch „Idle“ sagt
            _ if matches!(c, Conn::Grbl(_)) && self.stop_plan(&state) == "hold-reset" => 3200,
            // steht, aber Spindel oder Laser läuft noch: ausschalten, nichts bleibt ohne Aufsicht an
            "Idle" if matches!(c, Conn::Grbl(_)) => {
                let off = off_for_close(self.watch.snap().acc.as_deref(), self.tool_on.get());
                for l in &off {
                    let _ = c.send_line(l);
                }
                return Duration::from_millis(if off.is_empty() { 0 } else { 300 });
            }
            "Run" | "Jog" | "Home" | "Hold" => 300,
            _ => return Duration::ZERO,
        };
        let _ = self.stop(); // Verbindung eben gerissen: dann ist nichts mehr anzuhalten
        Duration::from_millis(ms)
    }

    /// Beenden, erster Teil: Halt schicken, noch nicht warten. So bekommen mehrere Maschinen ihn zur selben Zeit
    /// (close_slots in lib.rs); `shut` wartet dann auf alle zusammen
    pub fn close_begin(&mut self) -> Option<(Conn, Duration)> {
        self.note_stop();
        self.zero_undo = None;
        self.connecting = None;
        let wait = self.halt_for_close();
        self.conn.take().map(|c| (c, wait))
    }

    /// Beenden, zweiter Teil: warten, bis der Halt überall angekommen ist, dann alle Verbindungen schließen
    pub fn shut(all: Vec<(Conn, Duration)>) {
        let t0 = Instant::now();
        while all.iter().any(|(c, d)| t0.elapsed() < *d && !c.stop_arrived()) {
            std::thread::sleep(Duration::from_millis(10));
        }
        for (c, _) in all {
            c.shutdown();
        }
    }

    /// beim Beenden des Programms: wie `close`, aber wartet, bis der Halt angekommen ist
    pub fn close_blocking(&mut self) {
        Link::shut(self.close_begin().into_iter().collect());
    }

    /// Nachrichten abholen, Zustand nachführen; gibt Zeilen für die Konsole (Texte der App: m.*, grbl.*)
    pub fn poll(&mut self, tx: &Texts) -> Vec<String> {
        let mut out = Vec::new();
        if let Some((rx, target, at)) = self.connecting.as_ref() {
            match rx.try_recv() {
                Ok(r) => {
                    let (target, at) = (target.clone(), *at);
                    self.connecting = None;
                    match r {
                        // inzwischen Stopp gedrückt: ein gestoppter Ablauf bleibt gestoppt – nicht verbinden
                        Ok(c) if self.stops() != at => c.shutdown(),
                        Ok(c) => {
                            self.conn = Some(c);
                            self.target = target;
                        }
                        Err(e) => {
                            out.push(tx.tv("m.connectFailed", &[("port", target.clone()), ("e", e.chars().take(200).collect())]));
                            if !target.starts_with("k40:") {
                                out.push(tx.t("m.ruidaConnectHelp"));
                            }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.connecting = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let num = |v: &Value| v.as_i64().map(|n| n.to_string()).unwrap_or_else(|| "?".into());
        let err_text = |code: &Value| {
            let k = format!("grbl.err.{}", num(code));
            if tx.has_key(&k) { tx.t(&k) } else { tx.t("grbl.errUnknown") }
        };
        while let Ok(e) = self.rx.try_recv() {
            let v = &e.v;
            match e.name.as_str() {
                "machine-status" => {
                    self.state = state_text(v);
                    self.mpos = xyz(&v["mpos"]).or(self.mpos);
                    self.wpos = xyz(&v["wpos"]).or(self.wpos);
                    self.feed = v["feed"].as_f64();
                    self.spindle = v["spindle"].as_f64();
                    self.last_status = Some(Instant::now());
                    if std::mem::take(&mut self.stop_due) && ["Idle", "Alarm", "Hold"].iter().any(|s| self.state.starts_with(s)) {
                        self.stopped_at = self.wpos;
                    }
                    self.ext = v["ext"].clone();
                    if let Some(o) = v["ov"].as_array().filter(|a| a.len() == 3) {
                        self.ov = [0, 1, 2].map(|i| o[i].as_f64().unwrap_or(100.0));
                    }
                    if !self.state.starts_with("Alarm") {
                        self.alarm = None;
                    }
                    let fw = self.firmware.as_deref().and_then(|f| f.split_whitespace().next()).unwrap_or("");
                    self.home.set(next_home(self.home.get(), &self.state, fw));
                }
                "machine-welcome" => {
                    self.welcomes += 1;
                    self.firmware = v["firmware"].as_str().map(|f| format!("{f} {}", v["version"].as_str().unwrap_or("")).trim().to_string());
                    // resetInfo + requestInfo nach 150 ms (nicht Marlin, K40, Ruida)
                    if !matches!(v["firmware"].as_str(), Some("Marlin" | "K40" | "Ruida")) {
                        (self.info, self.info_asked) = (Default::default(), false);
                        self.info_due = Some(Instant::now() + std::time::Duration::from_millis(150));
                    }
                    out.push(v["raw"].as_str().unwrap_or("").to_string());
                    // über die GRBL-Verbindung meldet sich eine andere Firmware (m.notGrbl)
                    if let Some(fw) = v["firmware"].as_str().filter(|f| self.is_grbl() && matches!(*f, "Marlin" | "Smoothieware")) {
                        out.push(tx.tv("m.notGrbl", &[("fw", fw.to_string())]));
                    }
                }
                "machine-line" => {
                    // Antwort auf das `$$` des Start-Ablaufs: alle Einstellungen davor sind schon da
                    if let Some((id, done)) = self.read.as_mut() {
                        if matches!(v["kind"].as_str(), Some("ok" | "error" | "timeout")) && v["id"].as_u64() == Some(*id) {
                            *done = true;
                        }
                    }
                    match v["kind"].as_str() {
                        Some("setting") => {
                            if let (Some(k), Some(val)) = (v["key"].as_str(), v["value"].as_str()) {
                                // $13=1: Positionen in Zoll – die Anzeige und alle Grenzen stimmten nicht (warnInchReports)
                                if k == "$13" {
                                    let inch = crate::importdxf::parse_float(val.trim()) == 1.0;
                                    if inch && !self.inches {
                                        out.push(tx.t("unit.board13"));
                                    }
                                    self.inches = inch;
                                }
                                self.settings.insert(k.chars().take(16).collect(), val.chars().take(200).collect());
                                // wie die App: Einstellungszeilen nur als Antwort auf ein einzeln gefragtes `$n` in die
                                // Konsole (takeSettingEcho), Passwörter verdeckt – nie die ganze $$-Liste
                                if let Some(echo) = self.take_setting_echo(k, val) {
                                    out.push(format!("[{}] {echo}", tx.t("m.board")));
                                }
                            }
                        }
                        Some("msg") | Some("text") => {
                            let text = v["text"].as_str().unwrap_or("");
                            // Antwort auf das stille `$G` des Koordinatensystem-Abgleichs (muteNextParserReply)
                            if !(text.starts_with("[GC:") && self.watch.take_gc_mute()) {
                                out.push(mask_secrets(text));
                            }
                            // parseInfoLine: Board-Name, Version, Optionen …
                            if self.info.parse(text) {
                                self.info_new = true;
                            }
                        }
                        Some("error") => out.push(tx.tv("m.error", &[("code", num(&v["code"])), ("text", err_text(&v["code"]))])),
                        _ => {}
                    }
                }
                "machine-alarm" => {
                    self.alarm = v["code"].as_i64();
                    let text = crate::connhelp::alarm_text(v["code"].as_i64(), self.firmware.as_deref().unwrap_or(""), tx);
                    out.push(format!("[ALARM:{}] {text}", num(&v["code"])));
                }
                "machine-job-progress" if self.late_progress() => crate::remote::job_over(&self.id, self.ended == Some(true)),
                "machine-job-progress" => {
                    self.ended = None;
                    let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
                    // Job von der SD-Karte, der schon lief: einmal sagen (card.found)
                    let found = v["card"].as_str() == Some("found");
                    if found && !self.job.as_ref().is_some_and(|j| j.found) {
                        out.push(tx.t("card.found"));
                    }
                    self.job = Some(JobState {
                        found,
                        acked: n("acked"),
                        total: n("total"),
                        paused: v["paused"].as_bool() == Some(true),
                        sent: n("sent"),
                        stopping: v["stopping"].as_bool() == Some(true),
                        card: v["card"].is_string(),
                    });
                }
                "machine-job-error" => {
                    let line: String = v["line"].as_str().unwrap_or("").chars().take(80).collect();
                    if crate::run::has_m3_m4(&crate::run::without_comments(&line)) {
                        self.refused_on += 1;
                    }
                    let n = v["index"].as_u64().map(|i| (i + 1).to_string()).unwrap_or_else(|| "?".into());
                    out.push(tx.tv("m.jobError", &[("n", n), ("line", line), ("code", num(&v["code"])), ("text", err_text(&v["code"]))]));
                }
                // Ruida: der Stopp wurde nicht bestätigt – laut sagen, die Maschine fährt vielleicht noch
                "machine-stop-failed" => out.push(tx.t("m.stopFailed")),
                "machine-job-toolchange" => {
                    if let Some(j) = self.job.as_mut() {
                        j.paused = true;
                    }
                    let note: String = v["note"].as_str().unwrap_or("").chars().take(200).collect();
                    out.push(tx.tv("stream.toolChange", &[("note", note.clone())]));
                    let tool = v["tool"].as_u64().map(|t| t.min(9999) as u32);
                    self.change_at = v["index"].as_u64().map(|i| i as usize);
                    self.tool_change = Some((note, tool, v["m6"].as_bool() == Some(true)));
                }
                // Prüf-Lauf zu Ende: kein gefahrener Job (keine Makros, kein Fortsetzen, keine Einstiche) – chkrun.rs zeigt ihn
                "machine-job-done" if !v["check"].is_null() => {
                    self.job = None;
                    self.ended = Some(v["aborted"].as_bool() == Some(true));
                    self.tool_change = None;
                    self.checking = false;
                    self.check_done = Some(v.clone());
                }
                "machine-job-done" => {
                    self.ext_job.set(false);
                    // nach einem Job, der schon lief: jetzt erst nach den Board-Infos fragen (vorher verboten)
                    if self.job.as_ref().is_some_and(|j| j.found) {
                        self.info_due = Some(Instant::now() + Duration::from_millis(150));
                    }
                    self.job = None;
                    self.tool_change = None;
                    let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
                    self.last_done = Some((n("acked"), n("total")));
                    self.last_aborted = v["aborted"].as_bool() == Some(true);
                    self.ended = Some(self.last_aborted);
                    (self.stopped_at, self.stop_due) = if self.last_aborted { (self.wpos, true) } else { (None, false) };
                    // ein Probelauf ist kein fertiger Job: keine Makros, keine Auftragsliste
                    if v["aborted"].as_bool() != Some(true) && !self.dry {
                        self.finished += 1;
                        self.ok_job = n("errors") == 0;
                    }
                    if v["aborted"].as_bool() == Some(true) {
                        let r = format!("m.reason.{}", v["reason"].as_str().unwrap_or("stopped"));
                        let reason = if tx.has_key(&r) { tx.t(&r) } else { v["reason"].as_str().unwrap_or("").chars().take(40).collect() };
                        out.push(tx.tv("m.jobAborted", &[("reason", reason), ("n", num(&v["acked"])), ("total", num(&v["total"]))]));
                    } else {
                        out.push(tx.tv("m.jobDone", &[("total", num(&v["total"])), ("errors", num(&v["errors"]))]));
                    }
                }
                "machine-disconnected" => {
                    self.note_stop();
                    let in_job = self.job.is_some() || self.ext_job.get();
                    self.ext_job.set(false);
                    self.read = None;
                    self.conn = None;
                    self.tool_change = None;
                    let job = self.job.take();
                    let card = job.as_ref().is_some_and(|j| j.card);
                    // so weit kam unser Job: „Job fortsetzen“ schlägt nach dem Verbinden diese Stelle vor
                    if let Some(j) = job.filter(|j| !j.card && !j.found && !self.checking) {
                        self.last_done = Some((j.acked, j.total));
                        self.last_aborted = true;
                        (self.stopped_at, self.stop_due) = (None, false);
                    }
                    self.state.clear();
                    out.push(tx.tv("m.lost", &[("e", self.target.clone())]));
                    // die Karte steckt im Board: es arbeitet ohne uns weiter
                    if card {
                        out.push(tx.t("card.lost"));
                    } else if in_job {
                        out.push(tx.t("nat.lostInJob"));
                    }
                    if std::mem::take(&mut self.checking) {
                        out.push(tx.t("chk.lost"));
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// takeSettingEcho (machine.ts): nur gefragt, nur 10 s, Passwörter verdeckt
    fn take_setting_echo(&self, key: &str, value: &str) -> Option<String> {
        let at = self.asked.borrow_mut().remove(&key.to_lowercase())?;
        if at.elapsed() > Duration::from_secs(10) {
            return None;
        }
        // $52/$54 = WLAN-Passwörter der MKS DLC32
        Some(if SECRET_SETTINGS.contains(&key.to_lowercase().as_str()) || ["$52", "$54"].contains(&key) { format!("{key}=••••••••") } else { mask_secrets(&format!("{key}={value}")) })
    }

    fn c(&self) -> Result<&Conn, String> {
        self.conn.as_ref().filter(|m| m.is_alive()).ok_or_else(|| "not connected".to_string())
    }

    /// nur GRBL-Familie (Einstellungen lesen, Antasten …)
    fn m(&self) -> Result<&Machine, String> {
        match self.c()? {
            Conn::Grbl(m) => Ok(m),
            _ => Err("not-grbl".into()),
        }
    }

    /// eine Zeile senden (Konsole, Knöpfe). Während eines Jobs nicht – dort gehen nur Pause und Stopp. Marlin, Ruida
    /// und K40 übersetzen die GRBL-Zeile selbst (wie machine_send in der App)
    /// requestInfo: ist es Zeit, still `$I` zu fragen? (nur GRBL-Familie, verbunden, ohne Job, einmal je Verbindung)
    pub fn info_poll(&mut self) -> bool {
        let due = self.info_due.is_some_and(|t| Instant::now() >= t);
        if !due || self.info_asked || !self.connected() || !self.is_grbl() || self.has_job() {
            return false;
        }
        self.info_due = None;
        self.info_asked = true;
        match self.c().and_then(|c| c.ctl().send_line("$I")) {
            Ok(_) => true,
            Err(_) => {
                self.info_asked = false;
                false
            }
        }
    }

    /// Handzeilen während eines Jobs (canCommand der App): nur in seiner Pause, nie bei einem Job von der SD-Karte, nie bei
    /// Ruida/K40 – und bei GRBL nur, wenn die Steuerung wirklich steht (machine.rs `hand_ready`). Ohne Job immer Ok.
    /// Err: "job", "hold" (Vorschub-Halt: die Zeile liefe erst nach „Weiter“), "wait" (steht noch nicht sicher)
    pub fn hand_ok(&self) -> Result<(), String> {
        let c = self.c()?;
        // Prüf-Lauf: vom Klick an gesperrt – der Faden, der ihn einschaltet, hat die Steuerung vielleicht noch nicht belegt
        if self.checking {
            return Err("job".into());
        }
        if !self.has_job() {
            return Ok(());
        }
        match c {
            Conn::Grbl(m) => {
                m.hand_ready()?;
                // Pause eben erst gedrückt: das letzte „Leerlauf“ ist vielleicht von davor
                let old = self.pause_at.get().is_some_and(|p| self.last_status.is_none_or(|s| s < p + Duration::from_millis(100)));
                if old { Err("wait".into()) } else { Ok(()) }
            }
            Conn::Marlin(_) if self.job.as_ref().is_some_and(|j| j.paused && !j.stopping) => Ok(()),
            _ => Err("job".into()),
        }
    }

    /// In der Job-Pause von Hand gefahren und noch nicht fertig? Dann geht „Weiter“ noch nicht
    pub fn hand_moving(&self) -> bool {
        let Some(Conn::Grbl(m)) = self.conn.as_ref() else { return false };
        m.has_job() && (m.hand_busy() || self.hand_at.get().is_some_and(|h| self.last_status.is_none_or(|s| s < h + Duration::from_millis(50))))
    }

    /// Spindel von einem eigenen Ablauf ein- oder ausgeschaltet (warmwin.rs): beim Trennen geht sie dann mit aus
    pub fn note_tool(&self, on: bool) {
        self.tool_on.set(on);
    }

    pub fn send(&self, line: &str) -> Result<(), String> {
        let c = self.c()?;
        self.hand_ok()?;
        if self.has_job() {
            self.hand_at.set(Some(Instant::now()));
        }
        let l: String = line.chars().filter(|c| !c.is_control()).take(250).collect();
        let id = c.ctl().send_line(l.trim())?;
        if let Some(on) = tool_switch(&l) {
            self.tool_on.set(on);
        }
        if c.protocol() == "grbl" {
            self.watch.note_home_line(&l, id);
            if moving_line(&l) {
                self.moved_at.set(Some(Instant::now()));
            }
        }
        // `$32` oder `$WiFi/Mode` allein: die Antwort ($32=…) in die Konsole (echoSettingReply in connw.rs)
        let t = l.trim();
        if t.len() > 1 && t.starts_with('$') && !t[1..].contains(|c: char| c == '=' || c == '$' || c.is_whitespace()) {
            self.asked.borrow_mut().insert(t.to_lowercase(), Instant::now());
        }
        if is_home_command(&l) && c.protocol() == "grbl" {
            self.home.set(Home::Pending);
        }
        // eine Handzeile kann das Koordinatensystem wählen oder zurücksetzen (wcs_note_manual_line)
        if c.protocol() == "grbl" {
            self.watch.note_manual_line(l.trim());
        }
        Ok(())
    }

    /// Einstellungen frisch lesen (`$$`) für den Start-Ablauf – kommt ohne Warten zurück; die Antwort sammelt `poll`
    /// (`settings`, `settings_answered`). Die alten Werte gelten ab jetzt als unbekannt. Nicht während eines Jobs.
    /// Nur GRBL-Familie.
    pub fn read_settings(&mut self) -> Result<u64, String> {
        let m = self.m()?;
        if m.has_job() {
            return Err("job".into());
        }
        let id = m.send_line("$$")?;
        self.settings.clear();
        self.read = Some((id, false));
        Ok(id)
    }

    /// Ist die Antwort ("ok"/"error") auf das `$$` mit dieser Nummer da?
    pub fn settings_answered(&self, id: u64) -> bool {
        self.read == Some((id, true))
    }

    /// Lesen vorbei (Antwort da, Zeit um oder abgebrochen): spätere Einstellungen gehen wieder in die Konsole
    pub fn end_read(&mut self) {
        self.read = None;
    }

    /// `stop_plan_now` mit der letzten Fahrzeile, von Hand (`send`) oder aus einem Ablauf (`Pio`)
    fn stop_plan(&self, state: &str) -> &'static str {
        let sent = self.moved_at.get().max(self.watch.moved());
        let report = sent.map(|t| self.last_status.and_then(|s| s.checked_duration_since(t)).map(|d| d.as_secs_f64() * 1000.0));
        stop_plan_now(state, sent.map(|t| t.elapsed().as_secs_f64() * 1000.0), report.flatten())
    }

    /// Stopp: tut immer etwas, was zum Zustand passt
    pub fn stop(&self) -> Result<(), String> {
        self.note_stop();
        let c = self.c()?;
        let m = match c {
            Conn::Grbl(m) => m,
            // Marlin: mit Job Warteschlange leeren, Job beenden, M410 + M5 (stop_job); ohne Job dasselbe ohne Job
            // (0x18 → Schnellstopp in marlin.rs). Nie GRBL-Bytes auf die Leitung: marlin.rs übersetzt sie
            Conn::Marlin(mm) => return if mm.has_job() { mm.stop_job() } else { mm.realtime(RT_RESET) },
            // Ruida (D8 01) und K40 („I“): Stopp schadet im Leerlauf nicht (remote_halt in lib.rs)
            Conn::Ruida(r) => return r.stop_job(),
            Conn::K40(k) => return k.stop_job(),
        };
        if m.has_job() {
            return m.stop_job();
        }
        // Prüfmodus wird gerade eingeschaltet: abbrechen und zurücksetzen (der Reset verlässt ihn)
        if self.checking && m.stop_job().is_ok() {
            return Ok(());
        }
        let state = self.motion_state();
        // Referenzfahrt: nur der Reset beendet sie (Halt und Jog-Abbruch wirken dort nicht) – auch im Ablauf
        // „Referenzfahrt und Nullpunkt“, der nach dem Stopp nichts mehr schickt (stops)
        if state.starts_with("Home") {
            return m.realtime(RT_RESET);
        }
        if self.probing.load(Ordering::SeqCst) {
            // Antasten: anhalten (Halt, Jog-Abbruch), erst wenn sie steht zurücksetzen – der Ablauf selbst schickt nach dem
            // Stopp nichts mehr (stops)
            m.realtime(RT_HOLD)?;
            m.realtime(RT_JOG_CANCEL)?;
            let (m2, st, braking) = (m.clone(), self.shared_state.clone(), self.braking.clone());
            braking.store(true, Ordering::SeqCst);
            std::thread::spawn(move || {
                let t0 = Instant::now();
                loop {
                    std::thread::sleep(Duration::from_millis(50));
                    let s = st.lock().map(|s| s.clone()).unwrap_or_default();
                    if probe_stop_settled(&s, t0.elapsed().as_millis() as f64, 3000.0) {
                        break;
                    }
                }
                let _ = m2.realtime(RT_RESET);
                braking.store(false, Ordering::SeqCst);
            });
            return Ok(());
        }
        let plan = self.stop_plan(&state);
        // eben geschickte Fahrt, Bericht steht noch auf „Idle“: erst einen frischen Bericht abwarten (Halt, dann Reset)
        let min_ms = if plan == "hold-reset" && stop_plan_for(&state) == "none" { 500.0 } else { 0.0 };
        match plan {
            "hold-reset" => match self.brake() {
                Some(b) => b.begin(min_ms),
                None => m.realtime(RT_HOLD),
            },
            "reset" => m.realtime(RT_RESET),
            "jog-cancel" => m.realtime(RT_JOG_CANCEL),
            // Leerlauf, Alarm, unbekannt: Jog-Abbruch schadet nie und hält eine Fahrt an, die noch nicht gemeldet ist
            _ => m.realtime(RT_JOG_CANCEL),
        }
    }

    /// Pause: GRBL ohne Job = Vorschub-Halt; andere nur mit Job (die App pausiert dort nur einen Job)
    pub fn pause(&self) -> Result<(), String> {
        let c = self.c()?;
        if self.has_job() {
            self.pause_at.set(Some(Instant::now()));
            c.ctl().pause_job()
        } else if let Conn::Grbl(m) = c {
            m.realtime(RT_HOLD)
        } else {
            Ok(())
        }
    }

    pub fn resume(&self) -> Result<(), String> {
        let c = self.c()?;
        if self.has_job() {
            if self.hand_moving() {
                return Err("wait".into());
            }
            c.ctl().resume_job()
        } else if let Conn::Grbl(m) = c {
            // Stopp gedrückt, sie bremst noch: „~“ ließe sie wieder losfahren
            if self.braking.load(Ordering::SeqCst) {
                return Ok(());
            }
            m.realtime(RT_RESUME)
        } else {
            Ok(())
        }
    }

    /// Job starten – NUR aus dem Start-Ablauf (run.rs, nach den Prüfungen und der Checkliste)
    pub fn start_job(&mut self, lines: Vec<String>) -> Result<usize, String> {
        let c = self.c()?;
        let ext = c.own_job().is_none();
        let n = c.ctl().start_job(lines)?;
        (self.pause_at, self.hand_at, self.moved_at) = (Cell::new(None), Cell::new(None), Cell::new(None));
        if ext {
            self.ext_job.set(true);
        }
        self.last_done = None;
        self.refused_on = 0;
        self.change_at = None;
        self.dry = false;
        self.ended = None;
        (self.stopped_at, self.stop_due) = (None, false);
        Ok(n)
    }

    /// Läuft gerade ein Auftrag, der zählt? Prüf-Lauf und Probelauf tun das nicht. Er läuft, bis `poll` sein Ende abgeholt
    /// hat: die Steuerung streicht ihn in ihrem Faden schon vorher. Wer genau dazwischen hinschaut, sähe sonst keinen Auftrag
    /// mehr und noch kein „fertig“ – und hielte ihn für abgebrochen
    pub fn real_job(&self) -> bool {
        let open = self.has_job() || (self.conn.is_some() && self.job.is_some());
        open && !self.checking && !self.dry
    }

    /// Prüf-Lauf starten (`$C`, machine.rs check_job) – NUR aus dem Start-Ablauf (run.rs). Das Einschalten wartet bis zu
    /// 2 s auf die Bestätigung, darum im eigenen Faden; die Antwort kommt über den Kanal
    pub fn start_check(&mut self, lines: Vec<String>) -> Result<std::sync::mpsc::Receiver<Result<usize, String>>, String> {
        let m = self.m().map_err(|_| "not-grbl".to_string())?.clone();
        if self.has_job() || self.job.is_some() {
            return Err("busy".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.checking = true;
        self.check_done = None;
        std::thread::spawn(move || {
            let _ = tx.send(m.check_job(lines));
        });
        Ok(rx)
    }

    /// Joggen sofort abbrechen (0x85 bei GRBL; Marlin: M410 + M5, Ruida/K40: nichts – wie realtime(jogCancel) der App);
    /// im Job nichts (dort gilt Stopp)
    pub fn jog_cancel(&self) -> Result<(), String> {
        let c = self.c()?;
        // in der Job-Pause nur eine Fahrt von Hand an GRBL (0x85 löscht dort nur Jog-Schritte, nie Job-Zeilen)
        let hand = matches!(c, Conn::Grbl(_)) && self.job.as_ref().is_some_and(|j| j.paused && !j.card);
        if self.has_job() && !hand {
            return Err("job".into());
        }
        c.ctl().realtime(RT_JOG_CANCEL)
    }

    /// Override-Byte (0x90–0x9D) – GRBL-Familie roh, Marlin nur Vorschub (marlin.rs macht M220 daraus), sonst nichts
    pub fn override_byte(&self, b: u8) -> Result<(), String> {
        crate::ovpanel::send_override(self.c()?, b)
    }

    /// Reset (Strg-X): stoppt alles sofort, Spindel/Laser aus (Marlin/Ruida/K40 übersetzen 0x18 in ihren Stopp)
    pub fn reset(&self) -> Result<(), String> {
        self.note_stop();
        self.c()?.ctl().realtime(RT_RESET)
    }

    /// Freigeben wie die App (src-ui/pinh.rs, ohne das Umgehen der harten Endschalter): Reset, kurz warten, dann $X.
    /// $X bewegt nichts. Nicht während eines Jobs. Andere Steuerungen: nur `$X` (Marlin M999, K40 „IS2P“, Ruida nichts)
    pub fn unlock(&self) -> Result<(), String> {
        let c = self.c()?;
        if self.has_job() {
            return Err("job".into());
        }
        let Conn::Grbl(m) = c else {
            c.ctl().send_line("$X")?;
            return Ok(());
        };
        // der Reset darin beendet auch einen Start, der gerade vorbereitet wird
        self.note_stop();
        m.realtime(RT_RESET)?;
        let m2 = m.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            if m2.is_alive() && !m2.has_job() {
                let _ = m2.send_line("$X");
            }
        });
        Ok(())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.close_blocking();
    }
}

/// clampJog (core/src/cameraoffset.rs): X/Y-Schritt so kürzen, dass die Lage im Bett bleibt; steht sie schon
/// draußen, geht es nur zurück. Gibt den Schritt und die gekürzten Achsen.
pub fn clamp_jog(pos: [f64; 3], delta: [f64; 3], bed_w: f64, bed_h: f64) -> ([f64; 3], Vec<usize>) {
    let mut out = delta;
    let mut clamped = Vec::new();
    let max = [bed_w, bed_h];
    for i in 0..2 {
        let d = delta[i];
        if d == 0.0 || d.is_nan() || !(max[i] > 0.0) {
            continue;
        }
        let p = pos[i];
        let target = p + d;
        let mut ok = target;
        if d > 0.0 && target > max[i] {
            ok = p.max(max[i]);
        }
        if d < 0.0 && target < 0.0 {
            ok = p.min(0.0);
        }
        if ok != target {
            out[i] = to_fixed(ok - p, 3).parse::<f64>().unwrap_or(f64::NAN);
            clamped.push(i);
        }
    }
    (out, clamped)
}

/// Jog-Zeile wie die Pfeil-Knöpfe der App (src-ui/connw.rs): nur Achsen mit Weg, je 3 Stellen; None ohne Weg
pub fn jog_line(delta: [f64; 3], feed: f64) -> Option<String> {
    let axes: Vec<String> = delta
        .iter()
        .zip(['X', 'Y', 'Z'])
        .filter(|(d, _)| **d != 0.0 && !d.is_nan())
        .map(|(d, a)| format!("{a}{}", to_fixed(*d, 3)))
        .collect();
    (!axes.is_empty()).then(|| format!("$J=G21 G91 {} F{}", axes.join(" "), js_num(feed)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Previous zero" on the fake board: XY=0 somewhere, move, then undo gives exactly the old offset back, Z untouched
    #[test]
    fn previous_zero_comes_back() {
        use crate::fakegrbl::Board;
        use crate::machine::RT_STATUS;
        let old = [10.0, 5.0, -2.0];
        let (b, rd, wr) = Board::start([100.0, 50.0, -10.0], old, Box::new(|_| false));
        let tx = Texts::new("en");
        let mut link = Link::default();
        link.attach(rd, wr);
        let h = link.handle().unwrap();
        let fresh = |link: &mut Link, want: [f64; 3]| {
            let t0 = Instant::now();
            loop {
                let _ = h.realtime(RT_STATUS);
                std::thread::sleep(Duration::from_millis(20));
                link.poll(&tx);
                if link.mpos.zip(link.wpos).is_some_and(|(m, w)| (0..3).all(|i| (m[i] - w[i] - want[i]).abs() < 1e-6)) && link.state.starts_with("Idle") {
                    return;
                }
                assert!(t0.elapsed() < Duration::from_secs(3), "{:?} {:?} want {want:?}", link.mpos, link.wpos);
            }
        };
        fresh(&mut link, old);
        link.note_zero([true, true, false]);
        link.send("G10 L20 P0 X0 Y0").unwrap();
        fresh(&mut link, [100.0, 50.0, -2.0]);
        let u = link.zero_undo.unwrap();
        assert_eq!(u.commands(link.mpos.unwrap()), vec!["G21".to_string(), "G10 L20 P0 X90.000 Y45.000".to_string()]);
        for l in u.commands(link.mpos.unwrap()) {
            link.send(&l).unwrap();
        }
        fresh(&mut link, old);
        assert_eq!(b.wco(), old);
        // after disconnecting there is nothing to undo
        link.note_zero([false, false, true]);
        assert!(link.zero_undo.is_some());
        link.close();
        assert!(link.zero_undo.is_none());
    }

    #[test]
    fn stop_plan_like_the_app() {
        // Fälle wie tests/stopPlan.test.ts / rules.rs
        assert_eq!(stop_plan_for("Run"), "hold-reset");
        assert_eq!(stop_plan_for("Hold:1"), "reset");
        assert_eq!(stop_plan_for("Jog"), "jog-cancel");
        assert_eq!(stop_plan_for("Home"), "reset");
        assert_eq!(stop_plan_for("Idle"), "none");
        assert_eq!(stop_plan_for("Alarm:1"), "none");
        // eben geschickte Fahrt, noch kein neuer Bericht: Halt und Reset statt nur Jog-Abbruch
        assert_eq!(stop_plan_now("Idle", Some(80.0), None), "hold-reset");
        assert_eq!(stop_plan_now("Idle", Some(300.0), Some(150.0)), "hold-reset");
        // ein Bericht lange nach der Zeile sagt „Idle“: die Fahrt ist fertig
        assert_eq!(stop_plan_now("Idle", Some(2000.0), Some(1500.0)), "none");
        assert_eq!(stop_plan_now("Idle", Some(5000.0), None), "none");
        assert_eq!(stop_plan_now("Idle", None, None), "none");
        // Alarm bleibt Alarm, die anderen Zustände wie gehabt
        assert_eq!(stop_plan_now("Alarm:1", Some(50.0), None), "none");
        // zweiter Druck, solange sie noch bremst: wieder erst zu Ende bremsen; steht sie (Hold:0), gleich zurücksetzen
        assert_eq!(stop_plan_now("Hold:1", None, None), "hold-reset");
        assert_eq!(stop_plan_now("Hold:0", None, None), "reset");
        assert_eq!(stop_plan_now("Run", Some(50.0), None), "hold-reset");
        assert_eq!(stop_plan_now("Jog", Some(50.0), None), "jog-cancel");
        assert!(moving_line("G0 X0 Y0") && moving_line("g1 z-1 f300") && moving_line("G28") && moving_line("G53 G0 Z-1"));
        assert!(!moving_line("$H") && !moving_line("$J=G91 X1 F100") && !moving_line("G10 L20 P0 X0 Y0") && !moving_line("G92 Z0"));
        assert!(!moving_line("M3 S1000") && !moving_line("G90") && !moving_line("(go to X0)"));
        assert!(hold_settled("Hold:0", 0.0, 3000.0));
        assert!(!hold_settled("Hold:1", 100.0, 3000.0));
        assert!(!hold_settled("Run", 100.0, 3000.0));
        assert!(hold_settled("Run", 3000.0, 3000.0));
        assert!(hold_settled("Idle", 0.0, 3000.0));
    }

    #[test]
    fn typed_passwords_stay_hidden() {
        for (l, want) in [
            ("$54=geheim", "$54=••••••••"), ("$Sta/Password=geheim", "$Sta/Password=••••••••"), ("$WiFi/PSK=geheim", "$WiFi/PSK=••••••••"),
            ("[ESP401]P=54 T=S V=geheim", "[ESP401]••••••••"), ("[ESP101]geheim", "[ESP101]••••••••"), ("[ESP800] pwd=geheim", "[ESP800] pwd=••••••••"), ("$331=geheim", "$331=••••••••"),
        ] {
            assert_eq!(mask_typed(l), want);
        }
        for l in ["$130=300", "$H", "G0 X10 (pass=1)", "[ESP444]RESTART", "$54", "%x=5"] {
            assert_eq!(mask_typed(l), l);
        }
    }

    #[test]
    fn what_goes_off_before_disconnecting() {
        assert_eq!((tool_switch("M3 S500"), tool_switch("g1x5m05"), tool_switch("G0 X30"), tool_switch("M30")), (Some(true), Some(false), None, Some(false)));
        assert_eq!((tool_switch("$M3"), tool_switch("G1 X1 (M3)"), tool_switch("M5 M4")), (None, None, Some(true)));
        assert_eq!((coolant_switch("M8"), coolant_switch("M9"), coolant_switch("M80")), (Some(true), Some(false), None));
        assert!(off_for_close(Some(""), false).is_empty() && off_for_close(None, false).is_empty());
        assert_eq!(off_for_close(Some("S"), false), ["M5"]);
        assert_eq!(off_for_close(Some("SF"), true), ["M9", "M5"]);
        assert_eq!(off_for_close(None, true), ["M5"]);
    }

    /// Spindel oder Laser von Hand an, Maschine steht, dann trennen: erst aus, dann zu
    #[test]
    fn disconnecting_switches_the_tool_off() {
        use crate::fakegrbl::Board;
        let run = |cmds: &[&str]| {
            let (b, r, w) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
            let mut l = Link::default();
            l.attach(r, w);
            let t0 = Instant::now();
            while l.watch.snap().state != "Idle" && t0.elapsed() < Duration::from_secs(3) {
                let _ = l.handle().map(|m| m.realtime(b'?'));
                std::thread::sleep(Duration::from_millis(20));
            }
            for c in cmds {
                l.send(c).unwrap();
            }
            std::thread::sleep(Duration::from_millis(60));
            l.close_blocking();
            b.lines().into_iter().filter(|x| !x.starts_with('<')).collect::<Vec<_>>()
        };
        assert_eq!(run(&["M3 S1000"]), ["M3 S1000", "M5"]);
        assert_eq!(run(&["M3 S1000", "M5"]), ["M3 S1000", "M5"]);
        assert!(run(&[]).is_empty());
    }

    #[test]
    fn jog_lines() {
        assert_eq!(jog_line([10.0, 0.0, 0.0], 1000.0).as_deref(), Some("$J=G21 G91 X10.000 F1000"));
        assert_eq!(jog_line([-1.0, 1.0, 0.0], 200.0).as_deref(), Some("$J=G21 G91 X-1.000 Y1.000 F200"));
        assert_eq!(jog_line([0.0, 0.0, -0.1], 3000.0).as_deref(), Some("$J=G21 G91 Z-0.100 F3000"));
        assert_eq!(jog_line([0.0, 0.0, 0.0], 1000.0), None);
    }

    /// Fälle wie die Tests von cameraoffset.rs (clampJog); jog_bed prüft jogrules.rs selbst
    #[test]
    fn bed_limits_like_the_app() {
        let (w, h) = (300.0, 200.0);
        // bis zum Rand gekürzt, am Rand nichts mehr, von draußen nur zurück
        assert_eq!(clamp_jog([295.0, 10.0, 0.0], [10.0, -20.0, 5.0], w, h), ([5.0, -10.0, 5.0], vec![0, 1]));
        assert_eq!(clamp_jog([300.0, 0.0, 0.0], [1.0, -1.0, 0.0], w, h), ([0.0, 0.0, 0.0], vec![0, 1]));
        assert_eq!(clamp_jog([310.0, 50.0, 0.0], [-1.0, 1.0, 0.0], w, h), ([-1.0, 1.0, 0.0], vec![]));
        assert_eq!(clamp_jog([310.0, 50.0, 0.0], [1.0, 0.0, 0.0], w, h), ([0.0, 0.0, 0.0], vec![0]));
        // ohne Bettgrenze (eigener Nullpunkt) bleibt der Schritt
        assert_eq!(clamp_jog([295.0, 10.0, 0.0], [10.0, 0.0, 0.0], 0.0, 0.0), ([10.0, 0.0, 0.0], vec![]));
        assert_eq!(clamp_jog([0.1234, 0.0, 0.0], [-1.0, 0.0, 0.0], w, h).0[0], -0.123);
    }

    #[test]
    fn home_state_like_the_app() {
        use Home::*;
        assert_eq!(next_home(Unknown, "Idle", "GRBL"), Unknown);
        assert_eq!(next_home(Pending, "Run", "GRBL"), Pending);
        assert_eq!(next_home(Pending, "Idle", "GRBL"), Homed);
        assert_eq!(next_home(Homed, "Alarm:1", "GRBL"), Lost);
        assert_eq!(next_home(Lost, "Idle", "GRBL"), Lost);
        assert_eq!(next_home(Lost, "Home", "FluidNC"), Lost);
        assert_eq!(next_home(Unknown, "Home", "FluidNC"), Pending);
        assert_eq!(next_home(Unknown, "Home", "GRBL"), Unknown);
        assert!(is_home_command(" $h ") && !is_home_command("$HX") && !is_home_command("$H Y"));
    }

    /// jeder Stopp zählt – auch ohne Verbindung, und Trennen und Schließen ebenso (ein gestoppter Ablauf bleibt gestoppt)
    #[test]
    fn every_stop_counts() {
        let mut l = Link::default();
        let n = l.stops();
        let _ = l.stop();
        let _ = l.reset();
        l.close();
        l.close_blocking();
        assert_eq!(l.stops(), n + 4);
        let emit = l.emitter(Arc::new(|| {}));
        emit("machine-disconnected", "{}".into());
        let _ = l.poll(&Texts::new("en"));
        assert_eq!(l.stops(), n + 5);
    }

    /// Referenzfahrt (Issue 24): ■ und Stopp halten sie mit Reset an – auch wenn klassisches GRBL dabei schweigt und der
    /// zuletzt gemeldete Zustand noch „Idle“ heißt
    #[test]
    fn stop_really_ends_a_homing_run() {
        use crate::fakegrbl::Board;
        let tx = Texts::new("en");
        let wait = |l: &mut Link, what: &str, f: &dyn Fn(&Link) -> bool| {
            let t0 = Instant::now();
            while !f(l) {
                let _ = l.poll(&tx);
                assert!(t0.elapsed() < Duration::from_secs(10), "{what}: {}", l.state);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        for silent in [false, true] {
            for line in ["$H", "$hx"] {
                let (b, r, w) = Board::start([-5.0; 3], [0.0; 3], Box::new(|_| false));
                {
                    let mut s = b.sim.lock().unwrap();
                    (s.home_ms, s.home_silent) = (60_000, silent);
                }
                let mut l = Link::default();
                l.attach(r, w);
                wait(&mut l, "idle", &|l| l.state == "Idle");
                assert!(!l.homing() && !l.working());
                l.send(line).unwrap();
                // das Board hat die Zeile; erst dann anhalten
                wait(&mut l, "sent", &|_| b.lines().iter().any(|x| x.eq_ignore_ascii_case(line)));
                assert!(l.homing() && l.working(), "{line} {silent}");
                if silent {
                    std::thread::sleep(Duration::from_millis(400));
                    let _ = l.poll(&tx);
                    assert_eq!(l.state, "Idle", "klassisches GRBL: alter Zustand bleibt stehen");
                }
                l.stop().unwrap();
                wait(&mut l, "alarm", &|l| l.state.starts_with("Alarm"));
                assert_eq!(b.lines()[1..], ["<0x18>".to_string()], "nur der Reset, kein Jog-Abbruch");
                assert!(!l.homing());
                l.close_blocking();
            }
        }
    }

    /// Referenzfahrt zu Ende oder abgelehnt: danach gilt wieder der gemeldete Zustand, Stopp setzt nichts mehr zurück
    #[test]
    fn homing_ends_with_its_answer() {
        use crate::fakegrbl::Board;
        let tx = Texts::new("en");
        for (silent, refuse) in [(true, false), (false, false), (false, true)] {
            let (b, r, w) = Board::start([-5.0; 3], [0.0; 3], Box::new(|_| false));
            {
                let mut s = b.sim.lock().unwrap();
                s.home_silent = silent;
                if refuse {
                    s.canned.push(("$H".into(), "error:5\r\n".into()));
                }
            }
            let mut l = Link::default();
            l.attach(r, w);
            let t0 = Instant::now();
            while l.state != "Idle" {
                let _ = l.poll(&tx);
                assert!(t0.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(5));
            }
            l.send("$H").unwrap();
            let t0 = Instant::now();
            while l.homing() || b.lines().is_empty() {
                let _ = l.poll(&tx);
                assert!(t0.elapsed() < Duration::from_secs(10), "{silent} {refuse}");
                std::thread::sleep(Duration::from_millis(5));
            }
            l.stop().unwrap();
            std::thread::sleep(Duration::from_millis(100));
            assert_eq!(b.lines(), ["$H", "<0x85>"], "{silent} {refuse}");
            l.close_blocking();
        }
    }

    /// Trennen während der (schweigenden) Referenzfahrt: vorher anhalten
    #[test]
    fn closing_ends_a_silent_homing_run() {
        use crate::fakegrbl::Board;
        let tx = Texts::new("en");
        let (b, r, w) = Board::start([-5.0; 3], [0.0; 3], Box::new(|_| false));
        {
            let mut s = b.sim.lock().unwrap();
            (s.home_ms, s.home_silent) = (60_000, true);
        }
        let mut l = Link::default();
        l.attach(r, w);
        let t0 = Instant::now();
        while l.state != "Idle" {
            let _ = l.poll(&tx);
            assert!(t0.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        l.send("$H").unwrap();
        while b.lines().is_empty() {
            assert!(t0.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        l.close_blocking();
        assert_eq!(b.lines(), ["$H", "<0x18>"]);
    }

    #[test]
    fn home_lines() {
        use crate::probeio::is_home_line;
        for l in ["$H", " $h ", "$HX", "$HXY", "$H X"] {
            assert!(is_home_line(l), "{l}");
        }
        for l in ["$Hostname=cnc", "$HELP", "$$", "$J=X1", "G28", "H", ""] {
            assert!(!is_home_line(l), "{l}");
        }
    }

    /// Verbindung weg mitten im Job (Issue 17): zusätzlicher Hinweis; danach ist alles frei und es läuft nichts von selbst
    #[test]
    fn lost_in_a_job_says_what_to_do() {
        let tx = Texts::new("en");
        let lost = |job: bool| {
            let mut l = Link::default();
            let emit = l.emitter(Arc::new(|| {}));
            if job {
                emit("machine-job-progress", r#"{"acked":5,"total":10,"paused":false}"#.into());
            }
            emit("machine-disconnected", "{}".into());
            let out = l.poll(&tx);
            assert!(l.job.is_none() && !l.has_job() && !l.connected() && l.state.is_empty());
            out
        };
        assert_eq!(lost(false).len(), 1);
        let out = lost(true);
        assert_eq!((out.len(), out[1].clone()), (2, tx.t("nat.lostInJob")));
    }

    /// … und „Job fortsetzen“ kennt danach die Zeile, auch wenn wieder verbunden ist
    #[test]
    fn after_a_lost_connection_the_line_is_known() {
        let tx = Texts::new("en");
        let run = |progress: &str, checking: bool| {
            let mut l = Link::default();
            let emit = l.emitter(Arc::new(|| {}));
            l.checking = checking;
            emit("machine-job-progress", progress.into());
            emit("machine-disconnected", "{}".into());
            l.poll(&tx);
            let _ = l.fresh(Arc::new(|| {}));
            (l.last_done, l.last_aborted, l.finished)
        };
        assert_eq!(run(r#"{"acked":5,"total":10,"paused":false}"#, false), (Some((5, 10)), true, 0));
        // Prüf-Lauf und Karte: das Board arbeitet nicht (mehr) von hier aus
        assert_eq!(run(r#"{"acked":5,"total":10,"paused":false}"#, true), (None, false, 0));
        assert_eq!(run(r#"{"acked":5,"total":10,"paused":false,"card":"run"}"#, false), (None, false, 0));
        // ein normal beendeter Job ist nach dem Verbinden vergessen
        let mut l = Link::default();
        let emit = l.emitter(Arc::new(|| {}));
        emit("machine-job-done", r#"{"acked":10,"total":10,"errors":0,"aborted":false}"#.into());
        l.poll(&tx);
        assert!(l.last_done.is_some());
        let _ = l.fresh(Arc::new(|| {}));
        assert!(l.last_done.is_none());
    }

    #[test]
    fn events_update_the_state() {
        let mut l = Link::default();
        let emit = l.emitter(Arc::new(|| {}));
        emit("machine-status", r#"{"state":"Hold","sub":0,"mpos":[1,2,3],"wpos":[0.5,1,2],"feed":100,"spindle":0}"#.into());
        emit("machine-alarm", r#"{"code":2}"#.into());
        emit("machine-job-progress", r#"{"acked":5,"total":10,"paused":true}"#.into());
        let tx = Texts::new("de");
        let notes = l.poll(&tx);
        assert_eq!(l.state, "Hold:0");
        assert_eq!(*l.shared_state.lock().unwrap(), "Hold:0");
        assert_eq!((l.mpos, l.wpos), (Some([1.0, 2.0, 3.0]), Some([0.5, 1.0, 2.0])));
        assert_eq!(l.alarm, Some(2));
        assert_eq!(l.job, Some(JobState { acked: 5, total: 10, paused: true, ..Default::default() }));
        assert_eq!(notes.len(), 1);
        assert!(notes[0].starts_with("[ALARM:2] Software-Endschalter"), "{}", notes[0]);
        // ohne Verbindung geht nichts raus
        assert!(l.send("$X").is_err() && l.stop().is_err() && l.unlock().is_err() && l.jog_cancel().is_err());
    }
}
