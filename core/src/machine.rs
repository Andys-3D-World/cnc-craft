//! MASCHINEN-VERBINDUNG (GRBL & Co.)
//!
//! Läuft in zwei Hintergrund-Threads:
//!   - Lese-Thread: liest alle Antworten des Boards, ordnet "ok"/"error" den gesendeten Zeilen zu,
//!     wertet Statusberichte aus und meldet alles als Ereignis an die Oberfläche
//!   - Takt-Thread: fragt 5× pro Sekunde den Status ab ("?"), meldet den Job-Fortschritt,
//!     erkennt Job-Ende und Werkzeugwechsel
//!
//! Jobs werden HIER gesendet (nicht aus der Oberfläche): immer so viele Zeilen, wie in den
//! Empfangspuffer des Boards passen ("character counting", wie UGS/OpenBuilds/bCNC).
//! Dadurch läuft die Maschine flüssig ohne Ruckeln, und der Puffer läuft nie über.
//!
//! Der Port ist hier nur "etwas zum Lesen/Schreiben" – so lässt sich alles ohne Hardware testen.
//! Ereignisse gehen über `emit(name, json)` an die Oberfläche (siehe lib.rs).

use crate::checkmode::{self, EnterStep};
use crate::grbl::{self, classify, clean_line, comment_of, is_m6, is_tool_change, tool_word, CharCounter, Incoming, Sender, Status};
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub type Emit = Arc<dyn Fn(&str, String) + Send + Sync>;

pub const RT_STATUS: u8 = b'?';
pub const RT_HOLD: u8 = b'!';
pub const RT_RESUME: u8 = b'~';
pub const RT_RESET: u8 = 0x18;
/// Joggen abbrechen: GRBL leert sofort alle Jog-Fahrten (ohne Reset, die Position bleibt gültig)
pub const RT_JOG_CANCEL: u8 = 0x85;
/// Wartet eine Handzeile länger als das auf "ok", obwohl die Maschine steht, ging die Antwort verloren
pub const STALE_MANUAL: Duration = Duration::from_secs(5);
/// Älter ist ein Statusbericht nicht mehr „jetzt“: die Maschine schweigt
const STATUS_FRESH: Duration = Duration::from_millis(1500);
/// Live-Bearbeitung: so viele Zeilen hinter der nächsten zu sendenden bleiben gesperrt (Sicherheitsabstand)
pub const PATCH_MARGIN: usize = 5;

struct Job {
    lines: Vec<String>,      // bereinigte Zeilen
    notes: Vec<String>,      // Kommentar der Originalzeile (für Werkzeugwechsel)
    next: usize,             // nächste zu sendende Zeile
    acked: usize,            // bestätigte Zeilen
    paused: bool,
    tool_change: Option<String>,
    tc_tool: Option<u32>,    // Werkzeugnummer des Wechsels (T-Wort, bei "T2" + "M6" in zwei Zeilen das letzte T)
    tc_m6: bool,             // Wechsel kam von M6 (sonst M0/M1)
    last_t: Option<u32>,     // zuletzt gesehenes T-Wort im Job
    tc_announced: bool,
    /// während des Werkzeugwechsels kam ein „Pause“ (Handy, Konsole): das Board steht in „Hold“ und braucht ein „~“
    tc_held: bool,
    stopping: bool,
    errors: usize,
    /// Prüf-Lauf im Prüfmodus `$C` (checkmode.rs): Fehler sammeln statt anhalten, Werkzeugwechsel überspringen
    check: Option<checkmode::Found>,
}

/// A job the board reads from its own SD card (sdjob.rs). Started from here, or found running when connecting.
struct Card {
    lines: usize,       // lines in the file (100 when it is not known: percent)
    pct: f64,
    ours: bool,         // started from here
    stopping: bool,
    paused: bool,
    seen: bool,         // the board has reported "SD:…" at least once
    ran: bool,          // the machine has moved at least once
    failed: bool,       // the board reported an error in the file
    started: Instant,
    idle: Option<Instant>, // standing without "SD:…" since
}

impl Card {
    fn new(lines: usize, ours: bool) -> Card {
        Card { lines, pct: 0.0, ours, stopping: false, paused: false, seen: false, ran: false, failed: false, started: Instant::now(), idle: None }
    }
    fn acked(&self) -> usize { (self.pct / 100.0 * self.lines as f64).round() as usize }
    fn kind(&self) -> &'static str { if self.ours { "ours" } else { "found" } }
}

/// After its start line a file must have begun within this time
const CARD_START: Duration = Duration::from_secs(5);
/// Standing without "SD:…" for this long: the file is through
const CARD_END: Duration = Duration::from_millis(600);
/// After a stop the last status reports may still name the file
const CARD_QUIET: Duration = Duration::from_millis(1500);

struct Inner {
    counter: CharCounter,
    job: Option<Job>,
    card: Option<Card>,
    card_quiet: Option<Instant>, // no card job is taken over before this moment
    uploading: bool,             // a file is being written to the card: nothing else may reach the board
    wait_state: Option<Instant>, // just connected: lines wait until here for the first status report
    check_enter: Option<checkmode::Enter>, // `$C` ist unterwegs: wartet auf ok + Status „Check“ (check_job)

    wco: [f64; 3],
    wco_ext: Vec<f64>,   // the same for A, B, C
    axes: String,        // names of the axes after Z, if the board told them ([AXS:…])
    state: String,
    sub: Option<i32>,
    status_after_ack: bool,  // kam nach der letzten Bestätigung schon ein Statusbericht?
    last_status: Instant,    // wann kam der letzte Statusbericht?
    poll: bool,              // Statusabfrage (bei Marlin aus)
    last_progress: Instant,
    next_id: u64,            // Nummer für die nächste Handzeile
}

struct Shared {
    writer: Mutex<Box<dyn Write + Send>>,
    inner: Mutex<Inner>,
    alive: AtomicBool,
    emit: Emit,
    /// Zählt Jog-Abbrüche (0x85, Reset). Ein `$J=`, der noch auf Platz im Puffer wartet, während abgebrochen wird,
    /// geht NICHT mehr hinaus – sonst führe die Maschine nach dem Loslassen noch ein Stück.
    jog_cancels: AtomicU64,
}

/// Lose Verbindung zu einer Maschine: hält den Port nicht offen (für Beobachter, die in den Meldungen der Verbindung
/// selbst stecken – mit einem festen `Machine` hielten sich beide gegenseitig, und der Port bliebe nach dem Trennen belegt)
#[derive(Clone)]
#[allow(dead_code)] // nur das Probestück (native/src/probeio.rs)
pub struct MachineRef(std::sync::Weak<Shared>);

#[allow(dead_code)]
impl MachineRef {
    /// die Maschine, solange es sie noch gibt
    pub fn get(&self) -> Option<Machine> {
        self.0.upgrade().map(|sh| Machine { sh })
    }
}

#[derive(Clone)]
pub struct Machine {
    sh: Arc<Shared>,
}

// ---------------------------------------------------------------------
// kleine JSON-Helfer (ohne Bibliothek, damit dieser Teil allein testbar bleibt)
// ---------------------------------------------------------------------

pub fn jstr(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn jnum(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{}", (x * 1000.0).round() / 1000.0),
        _ => "null".into(),
    }
}

/// Axes A, B, C: {"names":"A","mpos":[…],"wpos":[…]}, or null with three axes
fn ext_json(st: &Status, inner: &mut Inner) -> String {
    if !st.wco_ext.is_empty() { inner.wco_ext = st.wco_ext.clone(); }
    let n = st.mpos_ext.len().max(st.wpos_ext.len());
    if n == 0 { return "null".into(); }
    let off = |i: usize| inner.wco_ext.get(i).copied().unwrap_or(0.0);
    let m: Vec<f64> = if st.mpos_ext.is_empty() { st.wpos_ext.iter().enumerate().map(|(i, v)| v + off(i)).collect() } else { st.mpos_ext.clone() };
    let w: Vec<f64> = if st.wpos_ext.is_empty() { st.mpos_ext.iter().enumerate().map(|(i, v)| v - off(i)).collect() } else { st.wpos_ext.clone() };
    let names: String = if inner.axes.len() == n { inner.axes.clone() } else { "ABC".chars().take(n).collect() };
    let list = |v: &[f64]| v.iter().map(|x| jnum(Some(*x))).collect::<Vec<_>>().join(",");
    format!("{{\"names\":{},\"mpos\":[{}],\"wpos\":[{}]}}", jstr(&names), list(&m), list(&w))
}

fn jxyz(v: Option<[f64; 3]>) -> String {
    match v {
        Some(a) => format!("[{},{},{}]", jnum(Some(a[0])), jnum(Some(a[1])), jnum(Some(a[2]))),
        None => "null".into(),
    }
}

impl Machine {
    /// lose Verbindung (MachineRef), die den Port nicht offen hält
    #[allow(dead_code)]
    pub fn downgrade(&self) -> MachineRef {
        MachineRef(Arc::downgrade(&self.sh))
    }

    /// Startet die Hintergrund-Threads für einen geöffneten Port.
    pub fn start(mut reader: Box<dyn Read + Send>, writer: Box<dyn Write + Send>, emit: Emit) -> Machine {
        let sh = Arc::new(Shared {
            writer: Mutex::new(writer),
            inner: Mutex::new(Inner {
                counter: CharCounter::new(128),
                job: None,
                card: None,
                card_quiet: None,
                uploading: false,
                wait_state: None,
                check_enter: None,
                wco: [0.0; 3],
                wco_ext: Vec::new(),
                axes: String::new(),
                state: String::new(),
                sub: None,
                status_after_ack: false,
                last_status: Instant::now(),
                poll: true,
                last_progress: Instant::now(),
                next_id: 1,
            }),
            alive: AtomicBool::new(true),
            jog_cancels: AtomicU64::new(0),
            emit,
        });
        let m = Machine { sh };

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
                                if acc.len() > 4096 { acc.clear(); } // Müll (z. B. Bootmeldung mit falscher Baudrate)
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

        // ---- Takt-Thread (Statusabfrage, Fortschritt, Job-Ende) ----
        let m2 = m.clone();
        thread::spawn(move || {
            while m2.sh.alive.load(Ordering::SeqCst) {
                let poll = m2.sh.inner.lock().map(|i| i.poll).unwrap_or(false);
                if poll { let _ = m2.write_raw(&[RT_STATUS]); }
                thread::sleep(Duration::from_millis(200));
                m2.tick();
            }
        });

        m
    }

    /// Läuft gerade ein Job? (für sicheres Trennen/Beenden)
    pub fn has_job(&self) -> bool {
        self.sh.inner.lock().map(|i| i.job.is_some() || i.card.is_some() || i.check_enter.is_some()).unwrap_or(false)
    }

    /// Right after connecting: the first line waits (at most 2 s) for the first status report. A board may be running a
    /// file from its SD card, and Grbl_ESP32 gets out of step when a line comes in then.
    pub fn wait_for_state(&self) {
        if let Ok(mut i) = self.sh.inner.lock() { i.wait_state = Some(Instant::now() + Duration::from_secs(2)); }
    }

    pub fn is_alive(&self) -> bool {
        self.sh.alive.load(Ordering::SeqCst)
    }

    pub fn shutdown(&self) {
        self.sh.alive.store(false, Ordering::SeqCst);
    }

    fn emit(&self, name: &str, json: String) {
        (self.sh.emit)(name, json);
    }

    fn write_raw(&self, bytes: &[u8]) -> Result<(), String> {
        let mut w = self.sh.writer.lock().map_err(|_| "writer lock".to_string())?;
        w.write_all(bytes).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())
    }

    // -----------------------------------------------------------------
    // Antworten des Boards
    // -----------------------------------------------------------------

    fn handle_line(&self, line: &str) {
        if let Some(names) = grbl::parse_axes(line) {
            if let Ok(mut i) = self.sh.inner.lock() { i.axes = names; }
        }
        match classify(line) {
            Incoming::Status(st) => self.on_status(st),
            Incoming::Ok => self.on_ack(None),
            Incoming::Error(code) => self.on_ack(Some(code)),
            Incoming::Alarm(code) => {
                self.emit("machine-alarm", format!("{{\"code\":{}}}", code));
                if let Ok(mut i) = self.sh.inner.lock() { if let Some(e) = i.check_enter.as_mut() { e.cancelled = true; } }
                // Alarm: GRBL hat angehalten und den Puffer verworfen
                self.abort_job_internal("alarm");
            }
            Incoming::Welcome(w) => {
                let (check_left, stopping) = {
                    let mut inner = self.sh.inner.lock().unwrap();
                    inner.counter.clear();
                    inner.counter.rx_size = 128;
                    inner.poll = w.firmware != "Marlin";
                    if let Some(e) = inner.check_enter.as_mut() { e.cancelled = true; }
                    // Prüf-Lauf: der Neustart nach dem zweiten `$C` ist das erwartete Ende, kein Abbruch
                    let leaving = inner.job.as_ref().is_some_and(|j| j.check.as_ref().is_some_and(|f| f.leaving.is_some()));
                    // our own Stop sent this reset: its thread ends the job and says why
                    let stopping = inner.job.as_ref().is_some_and(|j| j.stopping) || inner.card.as_ref().is_some_and(|c| c.stopping);
                    (if leaving { inner.job.take() } else { None }, stopping)
                };
                match check_left {
                    Some(job) => self.check_done(job, true),
                    None if stopping => {}
                    None => self.abort_job_internal("reboot"),
                }
                self.emit("machine-welcome", format!("{{\"firmware\":{},\"version\":{},\"raw\":{}}}",
                    jstr(&w.firmware), jstr(&w.version), jstr(&w.raw)));
            }
            Incoming::Opt(rx) => {
                if let Ok(mut inner) = self.sh.inner.lock() { inner.counter.rx_size = rx; }
                self.emit("machine-line", format!("{{\"kind\":\"msg\",\"text\":{}}}", jstr(line)));
            }
            Incoming::Setting(k, v) => {
                self.emit("machine-line", format!("{{\"kind\":\"setting\",\"key\":{},\"value\":{},\"text\":{}}}", jstr(&k), jstr(&v), jstr(line)));
            }
            Incoming::Msg(t) => {
                if t.contains("MSG:ERR") { self.card_failed(); } // FluidNC
                self.emit("machine-line", format!("{{\"kind\":\"msg\",\"text\":{}}}", jstr(&t)));
            }
            Incoming::Text(t) => {
                if t.to_lowercase().contains("error") { self.card_failed(); }
                self.emit("machine-line", format!("{{\"kind\":\"text\",\"text\":{}}}", jstr(&t)));
            }
        }
    }

    /// The board reports an error while it runs the file on the card ("error:20 in SD file at line 12")
    fn card_failed(&self) {
        if let Ok(mut i) = self.sh.inner.lock() { if let Some(c) = i.card.as_mut() { c.failed = true; } }
    }

    fn on_status(&self, st: Status) {
        let json;
        let mut found = false;
        {
            let mut inner = self.sh.inner.lock().unwrap();
            found |= card_status(&mut inner, &st);
            if let Some(w) = st.wco { inner.wco = w; }
            let wco = inner.wco;
            let mpos = st.mpos.or_else(|| st.wpos.map(|w| [w[0] + wco[0], w[1] + wco[1], w[2] + wco[2]]));
            let wpos = st.wpos.or_else(|| st.mpos.map(|m| [m[0] - wco[0], m[1] - wco[1], m[2] - wco[2]]));
            let ext = ext_json(&st, &mut inner);
            if let Some(e) = inner.check_enter.as_mut() { e.seen_check |= st.state == "Check"; }
            inner.state = st.state.clone();
            inner.sub = st.sub;
            inner.status_after_ack = true;
            inner.last_status = Instant::now();
            json = format!(
                "{{\"state\":{},\"sub\":{},\"mpos\":{},\"wpos\":{},\"feed\":{},\"spindle\":{},\"planner\":{},\"rx\":{},\"ov\":{},\"pins\":{},\"acc\":{},\"ext\":{}}}",
                jstr(&st.state),
                st.sub.map(|s| s.to_string()).unwrap_or_else(|| "null".into()),
                jxyz(mpos), jxyz(wpos), jnum(st.feed), jnum(st.spindle),
                st.planner.map(|s| s.to_string()).unwrap_or_else(|| "null".into()),
                st.rx.map(|s| s.to_string()).unwrap_or_else(|| "null".into()),
                st.ov.map(|o| format!("[{},{},{}]", o[0], o[1], o[2])).unwrap_or_else(|| "null".into()),
                st.pins.as_deref().map(jstr).unwrap_or_else(|| "null".into()),
                st.acc.as_deref().map(jstr).unwrap_or_else(|| "null".into()),
                ext
            );
        }
        if found { self.progress(true); } // first: the window must know of the job before it asks the board anything
        self.emit("machine-status", json);
    }

    /// "ok" (code = None) oder "error:N"
    fn on_ack(&self, code: Option<i32>) {
        let mut job_error: Option<(usize, i32)> = None;
        let mut manual = false;
        let mut manual_id: Option<u64> = None;
        {
            let mut inner = self.sh.inner.lock().unwrap();
            inner.status_after_ack = false;
            if code.is_some() {
                if let Some(c) = inner.card.as_mut() { c.failed = true; }
            }
            match inner.counter.pop() {
                Some(Sender::Job(idx)) => {
                    if let Some(job) = inner.job.as_mut() {
                        // M0/M6 gehen nie hinaus und werden nie bestätigt: ohne die Nummer hinkte die Zählung danach hinterher
                        job.acked = if job.check.is_some() { job.acked + 1 } else { job.acked.max(idx + 1) };
                        if let Some(c) = code {
                            job.errors += 1;
                            if let Some(f) = job.check.as_mut() {
                                f.add(idx, c); // Prüf-Lauf: merken und weiter – die Liste kommt am Ende
                            } else {
                                job.paused = true; // bei Fehler nicht weitersenden – du entscheidest
                                job_error = Some((idx, c));
                            }
                        }
                    }
                }
                Some(Sender::Manual(id)) => {
                    manual = true;
                    manual_id = Some(id);
                    if let Some(e) = inner.check_enter.as_mut().filter(|e| e.id == id) { e.ack = Some(code); }
                }
                None => manual = true, // "ok" ohne gesendete Zeile (z. B. nach Reset) – keiner Zeile zuordnen
            }
        }
        if let Some((idx, c)) = job_error {
            // Anhalten wie bei der Pause: sonst führe die Maschine noch alles, was schon in ihrem Puffer steht, und ein Laser
            // mit M3 brennte danach im Stand weiter. „Weiter“ hebt den Halt wieder auf
            let _ = self.write_raw(&[RT_HOLD]);
            let text = self.job_line(idx);
            self.emit("machine-job-error", format!("{{\"index\":{},\"code\":{},\"line\":{}}}", idx, c, jstr(&text)));
        } else if manual {
            let id = manual_id.map(|i| i.to_string()).unwrap_or_else(|| "null".into());
            match code {
                None => self.emit("machine-line", format!("{{\"kind\":\"ok\",\"id\":{}}}", id)),
                Some(c) => self.emit("machine-line", format!("{{\"kind\":\"error\",\"code\":{},\"id\":{}}}", c, id)),
            }
        }
        self.pump();
    }

    fn job_line(&self, idx: usize) -> String {
        let inner = self.sh.inner.lock().unwrap();
        inner.job.as_ref().and_then(|j| j.lines.get(idx).cloned()).unwrap_or_default()
    }

    // -----------------------------------------------------------------
    // Job senden
    // -----------------------------------------------------------------

    /// So viele Job-Zeilen senden, wie in den Puffer passen
    fn pump(&self) {
        let mut inner = self.sh.inner.lock().unwrap();
        loop {
            let Inner { counter, job, state, .. } = &mut *inner;
            let Some(job) = job.as_mut() else { return };
            if job.paused || job.stopping || job.tool_change.is_some() || job.next >= job.lines.len() { return; }
            // Prüf-Lauf: nur solange die Steuerung „Check“ meldet (sonst würde sie fahren), und nichts nach dem zweiten `$C`
            if let Some(f) = job.check.as_ref() {
                if f.leaving.is_some() || !checkmode::may_send(state) { return; }
            }
            let idx = job.next;
            if let Some(n) = tool_word(&job.lines[idx]) { job.last_t = Some(n); }
            if job.check.is_some() && is_tool_change(&job.lines[idx]) {
                // wie beim echten Job geht der Wechsel nicht hinaus – hier hält auch nichts an
                job.next += 1;
                continue;
            }
            if is_tool_change(&job.lines[idx]) {
                job.tool_change = Some(job.notes[idx].clone());
                job.tc_m6 = is_m6(&job.lines[idx]);
                job.tc_tool = if job.tc_m6 { job.last_t } else { None };
                job.tc_announced = false;
                job.next += 1;
                return;
            }
            let len = job.lines[idx].len() + 1;
            if !counter.can_send(len) { return; }
            let mut data = job.lines[idx].clone().into_bytes();
            data.push(b'\n');
            // Schreiben, während inner gesperrt ist (Reihenfolge immer: inner -> writer)
            let ok = match self.sh.writer.lock() {
                Ok(mut w) => w.write_all(&data).and_then(|_| w.flush()).is_ok(),
                Err(_) => false,
            };
            if !ok {
                job.paused = true;
                drop(inner);
                self.emit("machine-job-error", format!("{{\"index\":{},\"code\":-2,\"line\":{}}}", idx, jstr("write failed")));
                return;
            }
            counter.push(len, Sender::Job(idx));
            job.next += 1;
        }
    }

    pub fn start_job(&self, raw_lines: Vec<String>) -> Result<usize, String> {
        let mut lines = Vec::new();
        let mut notes = Vec::new();
        for l in &raw_lines {
            if let Some(c) = clean_line(l) {
                notes.push(comment_of(l));
                lines.push(c);
            }
        }
        if lines.is_empty() { return Err("empty".into()); }
        let n = lines.len();
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.job.is_some() || inner.card.is_some() || inner.uploading { return Err("busy".into()); }
            if inner.state == "Alarm" { return Err("alarm".into()); }
            if inner.check_enter.is_some() { return Err("busy".into()); }
            // noch im Prüfmodus (`$C` von Hand, oder das Verlassen kam nicht an): der Job liefe nur zum Schein durch
            if inner.state == "Check" { return Err("checkmode".into()); }
            inner.job = Some(Job { lines, notes, next: 0, acked: 0, paused: false, tool_change: None, tc_tool: None, tc_m6: false, last_t: None, tc_announced: false, tc_held: false, stopping: false, errors: 0, check: None });
            inner.last_progress = Instant::now() - Duration::from_secs(1);
        }
        self.pump();
        self.progress(true);
        Ok(n)
    }

    /// Programm im Prüfmodus der Steuerung durchlaufen lassen (checkmode.rs, Knopf „In der Steuerung prüfen“): erst `$C`,
    /// dann warten, bis das ok UND ein Statusbericht „Check“ da sind – höchstens `checkmode::CONFIRM`. Erst danach geht
    /// die erste Zeile hinaus; ohne Bestätigung nichts. Fehler werden gesammelt statt anzuhalten (machine-job-done mit
    /// "check"), am Ende verlässt ein zweites `$C` den Prüfmodus – die Steuerung startet dabei neu, das ist das erwartete
    /// Ende. Wartet (blockiert) bis zur Bestätigung; Stopp währenddessen bricht ab (stop_job).
    pub fn check_job(&self, raw_lines: Vec<String>) -> Result<usize, String> {
        if let Some((i, why)) = checkmode::refused_line(&raw_lines) { return Err(format!("refused:{i}:{why}")); }
        let mut lines = Vec::new();
        let mut notes = Vec::new();
        for l in &raw_lines {
            if let Some(c) = clean_line(l) {
                notes.push(comment_of(l));
                lines.push(c);
            }
        }
        if lines.is_empty() { return Err("empty".into()); }
        let n = lines.len();
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.job.is_some() || inner.card.is_some() || inner.uploading || inner.check_enter.is_some() { return Err("busy".into()); }
            if inner.state == "Alarm" { return Err("alarm".into()); }
            // `$C` nimmt die Steuerung nur im Leerlauf an (GRBL system.c: sonst error:8)
            if inner.state != "Idle" || inner.last_status.elapsed() > STATUS_FRESH || !inner.counter.is_empty() { return Err("notidle".into()); }
            {
                let mut w = self.sh.writer.lock().map_err(|_| "writer lock".to_string())?;
                w.write_all(b"$C\n").and_then(|_| w.flush()).map_err(|e| e.to_string())?;
            }
            let id = inner.next_id;
            inner.next_id += 1;
            inner.counter.push(3, Sender::Manual(id));
            inner.check_enter = Some(checkmode::Enter::new(id, Instant::now()));
        }
        loop {
            thread::sleep(Duration::from_millis(10));
            // entscheiden und den Job anlegen unter DERSELBEN Sperre: ein Stopp dazwischen (Reset) darf nicht übersehen werden
            let mut inner = self.sh.inner.lock().unwrap();
            let step = inner.check_enter.as_ref().map_or(EnterStep::Cancelled, |e| e.step(Instant::now()));
            if step == EnterStep::Wait { continue; }
            inner.check_enter = None;
            match step {
                EnterStep::Confirmed => {
                    inner.job = Some(Job {
                        lines: std::mem::take(&mut lines), notes: std::mem::take(&mut notes), next: 0, acked: 0, paused: false,
                        tool_change: None, tc_tool: None, tc_m6: false, last_t: None, tc_announced: false, tc_held: false, stopping: false, errors: 0,
                        check: Some(checkmode::Found::default()),
                    });
                    inner.last_progress = Instant::now() - Duration::from_secs(1);
                    break;
                }
                EnterStep::Refused(c) => return Err(format!("enter:{c}")),
                EnterStep::Timeout => return Err("timeout".into()),
                _ => return Err("stopped".into()),
            }
        }
        self.pump();
        self.progress(true);
        Ok(n)
    }

    /// Prüf-Lauf zu Ende (alle Zeilen beantwortet, zweites `$C` geschickt): `left` = die Steuerung hat den Prüfmodus verlassen
    fn check_done(&self, job: Job, left: bool) {
        let f = job.check.clone().unwrap_or_default();
        let check = f.json(left, |i| job.lines.get(i).cloned().unwrap_or_default());
        self.emit("machine-job-done", format!("{{\"aborted\":false,\"reason\":\"done\",\"acked\":{},\"sent\":{},\"total\":{},\"errors\":{},\"check\":{}}}",
            job.acked, job.next, job.lines.len(), f.count, check));
    }

    /// Laufenden Job ändern: Zeilen [from, from+delete) durch `insert` ersetzen.
    /// Nur Zeilen, die noch nicht gesendet sind – mit Sicherheitsabstand (`PATCH_MARGIN`) hinter `next`.
    /// `expect_total` = Zeilenzahl, von der die Oberfläche ausgeht (sonst wurde inzwischen etwas anderes geändert).
    /// Gibt die neue Zeilenzahl zurück.
    pub fn patch_job(&self, from: usize, delete: usize, insert: Vec<String>, expect_total: usize) -> Result<usize, String> {
        let mut lines = Vec::with_capacity(insert.len());
        let mut notes = Vec::with_capacity(insert.len());
        for l in &insert {
            // jede neue Zeile muss etwas zum Senden enthalten, sonst verrutscht die Zuordnung in der Oberfläche
            let c = clean_line(l).ok_or("empty line")?;
            notes.push(comment_of(l));
            lines.push(c);
        }
        let total = {
            let mut inner = self.sh.inner.lock().unwrap();
            let job = inner.job.as_mut().ok_or("no job")?;
            if job.stopping { return Err("stopping".into()); }
            if job.check.is_some() { return Err("check".into()); }
            if job.lines.len() != expect_total { return Err("changed".into()); }
            let end = from.checked_add(delete).ok_or("range")?;
            if end > job.lines.len() { return Err("range".into()); }
            if from < job.next + PATCH_MARGIN { return Err("locked".into()); }
            job.lines.splice(from..end, lines);
            job.notes.splice(from..end, notes);
            job.lines.len()
        };
        self.pump();
        self.progress(true);
        Ok(total)
    }

    /// Erste Zeile, die `patch_job` gerade noch ändern darf (None = kein Job) – nur für die Tests
    #[cfg(test)]
    pub fn patch_floor(&self) -> Option<usize> {
        let inner = self.sh.inner.lock().unwrap();
        inner.job.as_ref().map(|j| j.next + PATCH_MARGIN)
    }

    /// Bremst die Maschine gerade nach einem Halt (Hold:1)? Dann noch nicht zurücksetzen
    #[allow(dead_code)] // nur das native Programm fragt danach
    pub fn braking(&self) -> bool {
        let i = self.sh.inner.lock().unwrap();
        i.state == "Hold" && i.sub == Some(1)
    }

    /// Fährt die Maschine laut letztem Status (Auftrag, von Hand, Rahmen, zum Nullpunkt …)?
    pub fn moving(&self) -> bool {
        matches!(self.sh.inner.lock().unwrap().state.as_str(), "Run" | "Jog" | "Home")
    }

    pub fn pause_job(&self) -> Result<(), String> {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if let Some(c) = inner.card.as_mut() { c.paused = true; }
            else {
                let state = inner.state.clone();
                let j = inner.job.as_mut().ok_or("no job")?;
                if j.tool_change.is_some() && j.tc_announced {
                    // Sie steht schon am Werkzeugwechsel: Ein „!“ brächte sie in „Hold“, und dort beantwortet das Board
                    // keine Zeile des Wechsels mehr. Fährt sie gerade (Wechsel-Ablauf, von Hand), hält es sie an
                    if state == "Idle" { return Ok(()); }
                    j.tc_held = true;
                }
                j.paused = true;
            }
        }
        self.write_raw(&[RT_HOLD])?;
        self.progress(true);
        Ok(())
    }

    pub fn resume_job(&self) -> Result<(), String> {
        let was_tool_change;
        let held;
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if let Some(c) = inner.card.as_mut() {
                if c.stopping { return Ok(()); }
                c.paused = false;
                drop(inner);
                self.write_raw(&[RT_RESUME])?;
                self.progress(true);
                return Ok(());
            }
            let state = inner.state.clone();
            let job = inner.job.as_mut().ok_or("no job")?;
            // Stopp läuft schon (die Maschine bremst noch): ein „~“ ließe sie wieder losfahren
            if job.stopping { return Ok(()); }
            was_tool_change = job.tool_change.is_some() && job.tc_announced;
            held = std::mem::take(&mut job.tc_held) || state == "Hold";
            // Pause kurz vor einem Werkzeugwechsel: die letzten Bahnen davor laufen weiter, der Wechsel bleibt vorgemerkt
            // und hält danach wie sonst an (Issue #26: vorher ging „Weiter“ hier nicht, die Maschine blieb stehen)
            if was_tool_change || job.tool_change.is_none() {
                job.tool_change = None;
                job.tc_announced = false;
            }
            job.paused = false;
        }
        if !was_tool_change || held { self.write_raw(&[RT_RESUME])?; }
        self.pump();
        self.progress(true);
        Ok(())
    }

    /// Job abbrechen: anhalten (!), warten bis die Maschine steht, dann Reset (Puffer leeren).
    /// So gibt es keinen Alarm "Reset während der Fahrt".
    pub fn stop_job(&self) -> Result<(), String> {
        self.stop_with("stopped")
    }

    fn stop_with(&self, reason: &'static str) -> Result<(), String> {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            // Prüfmodus wird gerade eingeschaltet: abbrechen; der Reset beendet ihn, falls er schon an ist (es fährt nichts)
            if let Some(e) = inner.check_enter.as_mut() {
                e.cancelled = true;
                drop(inner);
                return self.realtime(RT_RESET);
            }
            if let Some(c) = inner.card.as_mut() {
                // a file on the card ends the same way: all three firmwares drop it at a reset
                if c.stopping { return Ok(()); }
                c.stopping = true;
                c.paused = true;
            } else {
                let job = inner.job.as_mut().ok_or("no job")?;
                if job.stopping { return Ok(()); }
                job.stopping = true;
                job.paused = true;
            }
        }
        self.write_raw(&[RT_HOLD])?;
        let m = self.clone();
        thread::spawn(move || {
            let t0 = Instant::now();
            loop {
                thread::sleep(Duration::from_millis(50));
                let (state, sub) = {
                    let i = m.sh.inner.lock().unwrap();
                    (i.state.clone(), i.sub)
                };
                // im Prüfmodus fährt nichts (und GRBL nimmt dort kein „!“ an): gleich zurücksetzen
                if (state == "Hold" && sub == Some(0)) || state == "Idle" || state == "Check" || t0.elapsed() > Duration::from_millis(2500) { break; }
            }
            let _ = m.write_raw(&[RT_RESET]);
            m.abort_job_internal(reason);
        });
        Ok(())
    }

    fn abort_job_internal(&self, reason: &str) {
        let (done, card) = {
            let mut inner = self.sh.inner.lock().unwrap();
            inner.counter.clear();
            let card = inner.card.take();
            if card.is_some() { inner.card_quiet = Some(Instant::now() + CARD_QUIET); }
            (inner.job.take(), card)
        };
        if let Some(c) = card { self.card_done(&c, Some(reason)); }
        if let Some(job) = done {
            // Prüf-Lauf: was bis hierher gefunden wurde; Reset, Neustart und Alarm beenden den Prüfmodus der Steuerung
            let check = job.check.as_ref().map(|f| format!(",\"check\":{}", f.json(true, |i| job.lines.get(i).cloned().unwrap_or_default()))).unwrap_or_default();
            self.emit("machine-job-done", format!("{{\"aborted\":true,\"reason\":{},\"acked\":{},\"sent\":{},\"total\":{},\"errors\":{}{}}}",
                jstr(reason), job.acked, job.next, job.lines.len(), job.errors, check));
        }
    }

    fn card_done(&self, c: &Card, aborted: Option<&str>) {
        let n = if aborted.is_some() { c.acked() } else { c.lines };
        self.emit("machine-job-done", format!("{{\"aborted\":{},\"reason\":{},\"acked\":{},\"sent\":{},\"total\":{},\"errors\":0,\"card\":\"{}\"}}",
            aborted.is_some(), jstr(aborted.unwrap_or("done")), n, n, c.lines, c.kind()));
    }

    /// Start the file on the SD card. `command` = start line for this firmware (sdjob.rs), `lines` = lines in the file.
    /// It must have been written before; the click on start is the user's.
    pub fn run_card(&self, command: &str, lines: usize) -> Result<(), String> {
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if inner.job.is_some() || inner.card.is_some() || inner.uploading || inner.check_enter.is_some() { return Err("busy".into()); }
            if inner.state == "Alarm" { return Err("alarm".into()); }
            // from the card the board refuses to start while anything is still moving
            if inner.state != "Idle" || inner.last_status.elapsed() > STATUS_FRESH || !inner.counter.is_empty() { return Err("busy".into()); }
            // written past the counter: Grbl_ESP32 never answers this line with "ok", FluidNC only when the file is through
            let mut w = self.sh.writer.lock().map_err(|_| "writer lock".to_string())?;
            w.write_all(format!("{command}\n").as_bytes()).and_then(|_| w.flush()).map_err(|e| e.to_string())?;
            drop(w);
            inner.card = Some(Card::new(lines.max(1), true));
        }
        self.progress(true);
        Ok(())
    }

    /// A file is being written to the card: until it is over nothing else may reach the board. Err = not now.
    pub fn begin_upload(&self) -> Result<(), String> {
        let mut inner = self.sh.inner.lock().unwrap();
        if inner.job.is_some() || inner.card.is_some() || inner.uploading || inner.check_enter.is_some() { return Err("busy".into()); }
        if inner.state == "Alarm" { return Err("alarm".into()); }
        if inner.state != "Idle" || !inner.counter.is_empty() { return Err("busy".into()); }
        inner.uploading = true;
        Ok(())
    }

    pub fn end_upload(&self) {
        if let Ok(mut i) = self.sh.inner.lock() { i.uploading = false; }
    }

    /// Takt: Werkzeugwechsel ankündigen, Job-Ende erkennen, Fortschritt melden
    fn tick(&self) {
        let mut announce: Option<(String, Option<u32>, bool, usize)> = None;
        let mut finished: Option<(usize, usize)> = None;
        let mut stale: Vec<u64> = Vec::new();
        let mut card: Option<(Card, Option<&str>)> = None;
        let mut check_end: Option<(Job, bool)> = None;
        let mut check_lost = false;
        {
            let mut inner = self.sh.inner.lock().unwrap();
            if let Some(end) = card_end(&inner) {
                inner.counter.clear();
                card = inner.card.take().map(|c| (c, end));
            }
            // Verlorene Antworten aufräumen (nur ohne Job und wenn die Maschine steht). Klassisches GRBL schweigt während
            // der Referenzfahrt ganz, dann ist das „Idle“ alt und die Antwort kommt noch
            if inner.job.is_none() && inner.state == "Idle" && inner.last_status.elapsed() < STATUS_FRESH {
                while let Some(id) = inner.counter.drop_stale_manual(STALE_MANUAL) { stale.push(id); }
            }
            let idle = inner.state == "Idle";
            let fresh = inner.status_after_ack;
            let buffer_empty = inner.counter.is_empty();
            let (state, last_status) = (inner.state.clone(), inner.last_status);
            let mut leave = false;
            let mut left: Option<bool> = None;
            if let Some(job) = inner.job.as_mut() {
                if !job.stopping {
                    if let Some(f) = job.check.as_ref() {
                        // Prüf-Lauf (checkmode.rs)
                        match f.leaving {
                            // zweites `$C` ist raus: Leerlauf gemeldet = verlassen (meist kommt vorher die Startmeldung);
                            // ohne beides nach LEAVE: Ende melden, die Steuerung ist vielleicht noch im Prüfmodus
                            Some(t0) if state == "Idle" && last_status > t0 => left = Some(true),
                            Some(t0) if t0.elapsed() > checkmode::LEAVE => left = Some(false),
                            Some(_) => {}
                            // nicht mehr im Prüfmodus, obwohl niemand ihn verlassen hat: anhalten wie beim Stopp
                            None if last_status.elapsed() < STATUS_FRESH && !checkmode::may_send(&state) => check_lost = true,
                            None if job.next >= job.lines.len() && buffer_empty && fresh && checkmode::must_leave(&state) => leave = true,
                            None => {}
                        }
                    } else if job.tool_change.is_some() && !job.tc_announced && !job.paused && buffer_empty && fresh && idle {
                        // (in einer Pause nicht: der Ablauf des Wechsels würde sonst von selbst losfahren)
                        job.tc_announced = true;
                        job.paused = true;
                        announce = job.tool_change.clone().map(|n| (n, job.tc_tool, job.tc_m6, job.next - 1));
                    } else if job.tool_change.is_none() && job.next >= job.lines.len() && buffer_empty && fresh && idle {
                        finished = Some((job.lines.len(), job.errors));
                    }
                }
            }
            if finished.is_some() { inner.job = None; }
            if let Some(l) = left {
                if let Some(job) = inner.job.take() { check_end = Some((job, l)); }
            }
            if leave {
                // Prüfmodus verlassen – die Steuerung setzt sich dabei selbst zurück (GRBL system.c: mc_reset)
                let wrote = match self.sh.writer.lock() {
                    Ok(mut w) => w.write_all(b"$C\n").and_then(|_| w.flush()).is_ok(),
                    Err(_) => false,
                };
                let id = inner.next_id;
                inner.next_id += 1;
                if wrote { inner.counter.push(3, Sender::Manual(id)); }
                if let Some(f) = inner.job.as_mut().and_then(|j| j.check.as_mut()) { f.leaving = Some(Instant::now()); }
            }
        }
        if let Some((job, l)) = check_end { self.check_done(job, l); }
        if check_lost { let _ = self.stop_with("checklost"); }
        if let Some((c, why)) = card { self.card_done(&c, why); }
        for id in stale {
            self.emit("machine-line", format!("{{\"kind\":\"timeout\",\"id\":{}}}", id));
        }
        if let Some((note, tool, m6, index)) = announce {
            let tool = tool.map(|n| n.to_string()).unwrap_or_else(|| "null".into());
            self.emit("machine-job-toolchange", format!("{{\"note\":{},\"tool\":{},\"m6\":{},\"index\":{}}}", jstr(&note), tool, m6, index));
            self.progress(true);
        }
        if let Some((total, errors)) = finished {
            self.emit("machine-job-done", format!("{{\"aborted\":false,\"reason\":\"done\",\"acked\":{},\"sent\":{},\"total\":{},\"errors\":{}}}", total, total, total, errors));
        } else {
            self.progress(false);
        }
    }

    fn progress(&self, force: bool) {
        let json = {
            let mut inner = self.sh.inner.lock().unwrap();
            if !force && inner.last_progress.elapsed() < Duration::from_millis(250) { return; }
            inner.last_progress = Instant::now();
            let buf = inner.counter.used();
            if let Some(c) = inner.card.as_ref() {
                format!("{{\"sent\":{n},\"acked\":{n},\"total\":{},\"paused\":{},\"toolChange\":false,\"stopping\":{},\"buffer\":0,\"card\":\"{}\"}}",
                    c.lines, c.paused, c.stopping, c.kind(), n = c.acked())
            } else { match inner.job.as_ref() {
                Some(j) => format!("{{\"sent\":{},\"acked\":{},\"total\":{},\"paused\":{},\"toolChange\":{},\"stopping\":{},\"buffer\":{}}}",
                    j.next, j.acked, j.lines.len(), j.paused, j.tool_change.is_some(), j.stopping, buf),
                None => return,
            } }
        };
        self.emit("machine-job-progress", json);
    }

    // -----------------------------------------------------------------
    // Einzelne Befehle
    // -----------------------------------------------------------------

    /// Einzelne Zeile (Konsole, $$, Joggen, Nullpunkt …). Während ein Job läuft, gesperrt.
    /// Gibt die Nummer der Zeile zurück – die Antwort ("ok"/"error") trägt dieselbe Nummer.
    /// 0 = nichts gesendet (leere Zeile / nur Kommentar).
    pub fn send_line(&self, line: &str) -> Result<u64, String> {
        let Some(clean) = clean_line(line) else { return Ok(0) };
        let len = clean.len() + 1;
        let t0 = Instant::now();
        // Jog-Schritt: gilt nur, solange seitdem nicht abgebrochen wurde (geprüft unter derselben Sperre wie realtime)
        let jog_gen = clean.starts_with("$J=").then(|| self.sh.jog_cancels.load(Ordering::SeqCst));
        loop {
            {
                let mut inner = self.sh.inner.lock().unwrap();
                if let Some(j) = inner.job.as_ref() {
                    if !j.paused { return Err("job running".into()); }
                }
                // a file from the card: no line at all, not even while paused (Grbl_ESP32 answers with an error and
                // may lose track of the file)
                if inner.card.is_some() { return Err("job running".into()); }
                if inner.uploading || inner.check_enter.is_some() { return Err("busy".into()); }
                if inner.state.is_empty() && inner.wait_state.is_some_and(|t| Instant::now() < t) {
                    drop(inner);
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                if jog_gen.is_some_and(|g| g != self.sh.jog_cancels.load(Ordering::SeqCst)) { return Err("jog cancelled".into()); }
                if inner.counter.can_send(len) {
                    let mut data = clean.clone().into_bytes();
                    data.push(b'\n');
                    {
                        let mut w = self.sh.writer.lock().map_err(|_| "writer lock".to_string())?;
                        w.write_all(&data).map_err(|e| e.to_string())?;
                        w.flush().map_err(|e| e.to_string())?;
                    }
                    let id = inner.next_id;
                    inner.next_id += 1;
                    inner.counter.push(len, Sender::Manual(id));
                    return Ok(id);
                }
            }
            if t0.elapsed() > Duration::from_secs(3) { return Err("busy".into()); }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Darf jetzt eine Handzeile hinaus (Joggen, Nullpunkt, Konsole)? Für das native Programm, strenger als `send_line`:
    /// in der Pause eines Jobs nur, wenn die Steuerung wirklich steht und jede Job-Zeile beantwortet ist. Im Vorschub-Halt
    /// (Hold) liest GRBL keine Zeilen – sie liefen erst nach „Weiter“, also an einer anderen Stelle als erwartet.
    /// Err: "job" = Job läuft (auch SD-Karte, Prüf-Lauf), "hold" = Halt, "wait" = steht noch nicht sicher.
    #[allow(dead_code)]
    pub fn hand_ready(&self) -> Result<(), &'static str> {
        let inner = self.sh.inner.lock().unwrap();
        if inner.card.is_some() || inner.uploading || inner.check_enter.is_some() { return Err("job"); }
        let Some(job) = inner.job.as_ref() else { return Ok(()) };
        if !job.paused || job.stopping || job.check.is_some() { return Err("job"); }
        if matches!(inner.state.as_str(), "Hold" | "Door") { return Err("hold"); }
        let stands = inner.state == "Jog" || (inner.state == "Idle" && (job.tc_announced || inner.status_after_ack));
        if !stands || inner.counter.has_job_lines() || inner.last_status.elapsed() > STATUS_FRESH { return Err("wait"); }
        Ok(())
    }

    /// Fährt noch etwas von Hand (Jog, Referenzfahrt) oder wartet eine Handzeile auf Antwort? Dann den Job nicht fortsetzen:
    /// während „Jog“ lehnt GRBL jede G-Code-Zeile ab (error:9)
    #[allow(dead_code)]
    pub fn hand_busy(&self) -> bool {
        let inner = self.sh.inner.lock().unwrap();
        matches!(inner.state.as_str(), "Jog" | "Home") || inner.counter.has_manual_lines()
    }

    /// Echtzeit-Befehl (ein Byte, wird sofort ausgeführt, ohne "ok")
    pub fn realtime(&self, byte: u8) -> Result<(), String> {
        if byte == RT_JOG_CANCEL {
            // Unter der Sperre von send_line: ein wartender `$J=` sieht den Abbruch, bevor er schreibt,
            // oder er ist schon vor dem 0x85 beim Board (dann löscht 0x85 ihn mit). Nie danach.
            let _guard = self.sh.inner.lock();
            self.sh.jog_cancels.fetch_add(1, Ordering::SeqCst);
            return self.write_raw(&[byte]);
        }
        if byte == RT_RESET {
            self.sh.jog_cancels.fetch_add(1, Ordering::SeqCst);
            // Reset leert den Puffer des Boards -> unsere Zählung auch
            self.write_raw(&[byte])?;
            self.abort_job_internal("reset");
            if let Ok(mut inner) = self.sh.inner.lock() { inner.counter.clear(); }
            return Ok(());
        }
        self.write_raw(&[byte])
    }
}

/// A status report and the job on the SD card: follow it, and take one over that nobody here has started (the board's own
/// screen, or the connection was lost meanwhile). True = just taken over.
fn card_status(inner: &mut Inner, st: &Status) -> bool {
    let now = Instant::now();
    let Some(pct) = st.sd else {
        if let Some(c) = inner.card.as_mut() {
            if st.state == "Idle" { c.idle.get_or_insert(now); } else { c.idle = None; c.ran |= st.state == "Run"; }
        }
        return false;
    };
    let quiet = inner.card_quiet.is_some_and(|t| now < t);
    let found = inner.card.is_none() && inner.job.is_none() && !quiet;
    if found { inner.card = Some(Card::new(100, false)); }
    if let Some(c) = inner.card.as_mut() {
        c.seen = true;
        c.idle = None;
        c.ran |= st.state == "Run";
        c.pct = pct;
        if !c.stopping { c.paused = matches!(st.state.as_str(), "Hold" | "Door"); }
    }
    found
}

/// Is the job on the SD card over? Some(None) = finished, Some(Some(reason)) = ended early
fn card_end(inner: &Inner) -> Option<Option<&'static str>> {
    let c = inner.card.as_ref()?;
    if c.stopping { return None; } // the stop ends it itself
    if inner.state == "Alarm" { return Some(Some("alarm")); }
    if inner.state != "Idle" || inner.last_status.elapsed() > STATUS_FRESH { return None; }
    if !c.seen && !c.ran { return (c.failed || c.started.elapsed() > CARD_START).then_some(Some("cardstart")); }
    if !c.idle.is_some_and(|t| t.elapsed() > CARD_END) { return None; }
    // a long file whose end never came into sight: the board has given up on it
    let short = c.seen && c.lines > 2000 && c.pct < 80.0;
    Some((c.failed || short).then_some("card"))
}

// =====================================================================
// TESTS mit einem simulierten GRBL-Board
// =====================================================================
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{channel, Receiver, Sender as TxS};

    /// Port-Ersatz: was wir schreiben, landet beim simulierten Board; seine Antworten lesen wir
    struct FakeReader { rx: Receiver<u8> }
    impl Read for FakeReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.rx.recv_timeout(Duration::from_millis(20)) {
                Ok(b) => {
                    buf[0] = b;
                    let mut n = 1;
                    while n < buf.len() {
                        match self.rx.try_recv() { Ok(b) => { buf[n] = b; n += 1; } Err(_) => break }
                    }
                    Ok(n)
                }
                Err(_) => Err(std::io::Error::new(ErrorKind::TimedOut, "timeout")),
            }
        }
    }
    struct FakeWriter { tx: TxS<u8> }
    impl Write for FakeWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            for &b in buf { let _ = self.tx.send(b); }
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    /// Simuliertes GRBL: 128 Zeichen Puffer, "führt" jede Zeile nach 2 ms aus
    struct Board { max_used: Arc<Mutex<usize>>, received: Arc<Mutex<Vec<String>>>, error_on: Option<String>, silent_on: Option<String> }

    fn spawn_board(board: Board) -> (Box<dyn Read + Send>, Box<dyn Write + Send>) {
        let (to_board_tx, to_board_rx) = channel::<u8>();
        let (from_board_tx, from_board_rx) = channel::<u8>();
        thread::spawn(move || {
            let send = |s: &str| for b in s.bytes() { let _ = from_board_tx.send(b); };
            send("Grbl 1.1h ['$' for help]\r\n");
            let mut line = Vec::new();
            let mut queue: std::collections::VecDeque<String> = Default::default();
            let mut used = 0usize;
            let mut running = 0u32;
            let mut hold = false;
            let mut homing: Option<Instant> = None; // $H: klassisches GRBL schweigt, bis die Referenzfahrt fertig ist
            loop {
                if homing.is_some_and(|t| Instant::now() >= t) { homing = None; send("ok\r\n"); }
                match to_board_rx.recv_timeout(Duration::from_millis(2)) {
                    Ok(b'?') if homing.is_some() => {}
                    Ok(b'?') => {
                        let st = if hold { "Hold:0" } else if running > 0 || !queue.is_empty() { "Run" } else { "Idle" };
                        send(&format!("<{}|MPos:1.000,2.000,3.000|FS:0,0|WCO:1.000,1.000,1.000>\r\n", st));
                    }
                    Ok(b'!') => hold = true,
                    Ok(b'~') => hold = false,
                    Ok(0x18) => { queue.clear(); used = 0; hold = false; running = 0; send("\r\nGrbl 1.1h ['$' for help]\r\n"); }
                    Ok(0x85) => board.received.lock().unwrap().push("<jog-cancel>".into()),
                    Ok(b'\n') => {
                        let l = String::from_utf8_lossy(&line).to_string();
                        line.clear();
                        used += l.len() + 1;
                        { let mut m = board.max_used.lock().unwrap(); if used > *m { *m = used; } }
                        board.received.lock().unwrap().push(l.clone());
                        queue.push_back(l);
                    }
                    Ok(b) => line.push(b),
                    Err(_) => {}
                }
                // eine Zeile "ausführen"
                if !hold && homing.is_none() {
                    if let Some(l) = queue.pop_front() {
                        used -= l.len() + 1;
                        running = 3;
                        if l == "$H" { homing = Some(Instant::now() + STALE_MANUAL + Duration::from_secs(2)); }
                        else if board.silent_on.as_deref() == Some(l.as_str()) { /* Antwort geht verloren */ }
                        else if board.error_on.as_deref() == Some(l.as_str()) { send("error:20\r\n"); } else { send("ok\r\n"); }
                    } else if running > 0 { running -= 1; }
                }
            }
        });
        (Box::new(FakeReader { rx: from_board_rx }), Box::new(FakeWriter { tx: to_board_tx }))
    }

    fn collect() -> (Emit, Arc<Mutex<Vec<(String, String)>>>) {
        let ev: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let e2 = ev.clone();
        let emit: Emit = Arc::new(move |n: &str, j: String| e2.lock().unwrap().push((n.to_string(), j)));
        (emit, ev)
    }

    fn wait_for(ev: &Arc<Mutex<Vec<(String, String)>>>, name: &str, secs: u64) -> Option<String> {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            if let Some((_, j)) = ev.lock().unwrap().iter().find(|(n, _)| n == name) { return Some(j.clone()); }
            thread::sleep(Duration::from_millis(10));
        }
        None
    }

    fn job(n: usize) -> Vec<String> {
        let mut v = vec!["G21 (mm)".to_string(), "G90".to_string()];
        for i in 0..n { v.push(format!("G1 X{}.123 Y{}.456 F1000 ; Kommentar", i, i)); }
        v
    }

    #[test]
    fn welcome_status_and_full_job() {
        let max_used = Arc::new(Mutex::new(0));
        let received = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(Board { max_used: max_used.clone(), received: received.clone(), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        let wel = wait_for(&ev, "machine-welcome", 2).expect("welcome");
        assert!(wel.contains("\"GRBL\""));
        let st = wait_for(&ev, "machine-status", 2).expect("status");
        assert!(st.contains("\"wpos\":[0,1,2]"), "{}", st); // MPos - WCO
        assert_eq!(m.start_job(job(200)).unwrap(), 202);
        let done = wait_for(&ev, "machine-job-done", 10).expect("job done");
        assert!(done.contains("\"aborted\":false"), "{}", done);
        assert_eq!(received.lock().unwrap().len(), 202);
        assert!(*max_used.lock().unwrap() <= 127, "buffer overflow: {}", max_used.lock().unwrap());
        assert_eq!(received.lock().unwrap()[2], "G1 X0.123 Y0.456 F1000");
        m.shutdown();
    }

    /// FluidNC names itself in its answers to $I and [ESP800] and in log lines. Before the fix for issue #12 each
    /// of them counted as a restart: the line counter was cleared, a running job was dropped as "reboot" and the
    /// app asked $I again, forever. Now only the real start message is one, even when a log line comes mid-job.
    #[test]
    fn fluidnc_answers_are_not_restarts() {
        let (to_board_tx, to_board_rx) = channel::<u8>();
        let (from_board_tx, from_board_rx) = channel::<u8>();
        thread::spawn(move || {
            let send = |s: &str| for b in s.bytes() { let _ = from_board_tx.send(b); };
            // as FluidNC 4.1 starts: a log line naming the firmware, then the start message
            send("[MSG:INFO: FluidNC v4.1.1 https://github.com/bdring/FluidNC]\r\n");
            send("\r\nGrbl 4.1 [FluidNC v4.1.1 (esp32-wifi) '$' for help]\r\n");
            let mut line = Vec::new();
            let mut moves = 0;
            loop {
                match to_board_rx.recv_timeout(Duration::from_millis(2)) {
                    Ok(b'?') => send("<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n"),
                    Ok(b'\n') => {
                        let l = String::from_utf8_lossy(&line).trim().to_string();
                        line.clear();
                        match l.as_str() {
                            "$I" => send("[VER:4.1 FluidNC v4.1.1 (esp32-wifi) :]\r\n[OPT:PHSEW]\r\n[CLUSTER:16]\r\n[MSG:INFO: Machine: Laser]\r\nok\r\n"),
                            "[ESP800]" => send("FW version: FluidNC v4.1.1 # FW target:fluidnc-embedded # hostname:fluidnc # axis:3\r\nok\r\n"),
                            _ => {
                                if l.starts_with("G1") {
                                    moves += 1;
                                    if moves == 5 { send("[MSG:INFO: FluidNC v4.1.1 https://github.com/bdring/FluidNC]\r\n"); }
                                }
                                send("ok\r\n");
                            }
                        }
                    }
                    Ok(b) if b >= 0x80 || b == b'!' || b == b'~' || b == 0x18 => {}
                    Ok(b) => line.push(b),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
            }
        });
        let (emit, ev) = collect();
        let m = Machine::start(Box::new(FakeReader { rx: from_board_rx }), Box::new(FakeWriter { tx: to_board_tx }), emit);
        let wel = wait_for(&ev, "machine-welcome", 2).expect("welcome");
        assert!(wel.contains("\"FluidNC\"") && wel.contains("v4.1.1"), "{}", wel);
        for _ in 0..3 { m.send_line("$I").unwrap(); }
        m.send_line("[ESP800]").unwrap();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(m.start_job(job(20)).unwrap(), 22);
        let done = wait_for(&ev, "machine-job-done", 10).expect("job done");
        assert!(done.contains("\"aborted\":false"), "{}", done);
        let welcomes = ev.lock().unwrap().iter().filter(|(n, _)| n == "machine-welcome").count();
        assert_eq!(welcomes, 1, "only the start message is a restart");
        m.shutdown();
    }

    #[test]
    fn tool_change_pauses_and_resumes() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: received.clone(), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        let mut lines = job(5);
        lines.push("M5".into());
        lines.push("M0 (WERKZEUGWECHSEL 2: 6 mm Fraeser)".into());
        lines.push("M3 S12000".into());
        lines.push("G1 X9 Y9".into());
        m.start_job(lines).unwrap();
        let tc = wait_for(&ev, "machine-job-toolchange", 5).expect("tool change");
        assert!(tc.contains("6 mm Fraeser"));
        assert!(!received.lock().unwrap().iter().any(|l| l == "M0"), "M0 must not be sent");
        assert!(!received.lock().unwrap().iter().any(|l| l == "M3 S12000"), "must wait at tool change");
        assert!(wait_for(&ev, "machine-job-done", 1).is_none());
        // während der Pause darf man joggen / nullen
        assert_eq!(m.hand_ready(), Ok(()));
        m.send_line("G10 L20 P1 Z0").unwrap();
        m.resume_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("done");
        assert!(done.contains("\"aborted\":false"));
        assert!(received.lock().unwrap().iter().any(|l| l == "M3 S12000"));
        m.shutdown();
    }

    /// Issue #26: Pause, wenn der Werkzeugwechsel schon als Nächstes dran ist. Weiter fährt die letzten Bahnen davor zu
    /// Ende, dann hält der Wechsel wie sonst an – in der Pause selbst beginnt er nie, übersprungen wird er auch nie
    #[test]
    fn pause_just_before_a_tool_change_can_be_resumed() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: received.clone(), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        let lines: Vec<String> = ["G1 X1", "G1 X2", "M5", "M0 (TOOL CHANGE 2)", "M3 S9000", "G1 X3", "M0 (TOOL CHANGE 3)", "G1 X4", "G1 X5"].iter().map(|s| s.to_string()).collect();
        m.start_job(lines).unwrap();
        m.pause_job().unwrap();
        thread::sleep(Duration::from_millis(700));
        assert!(wait_for(&ev, "machine-job-toolchange", 0).is_none(), "nothing starts while paused");
        m.resume_job().unwrap();
        m.resume_job().unwrap(); // zweimal geklickt: der Wechsel bleibt trotzdem
        let tc = wait_for(&ev, "machine-job-toolchange", 5).expect("tool change after the pause");
        assert!(tc.contains("\"index\":3"), "{tc}");
        assert!(!received.lock().unwrap().iter().any(|l| l == "M3 S9000"), "waits at the tool change");
        ev.lock().unwrap().retain(|(n, _)| n != "machine-job-toolchange");
        m.resume_job().unwrap();
        let tc = wait_for(&ev, "machine-job-toolchange", 5).expect("second tool change");
        assert!(tc.contains("\"index\":6"), "{tc}");
        // bestätigt sind alle Zeilen vor dem zweiten Wechsel – der erste (nie gesendet) zählt mit
        m.stop_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("stopped");
        assert!(done.contains("\"acked\":6"), "{done}");
        m.shutdown();
    }

    #[test]
    fn m6_tool_change_reports_tool_number() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: received.clone(), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        let mut lines = job(3);
        lines.push("T4".into());
        lines.push("M6 (TOOL CHANGE 2)".into());
        lines.push("M3 S12000".into());
        lines.push("M6 T7".into());
        lines.push("G1 X9 Y9".into());
        m.start_job(lines).unwrap();
        let tc = wait_for(&ev, "machine-job-toolchange", 5).expect("tool change");
        assert!(tc.contains("\"tool\":4") && tc.contains("\"m6\":true"), "{}", tc);
        assert!(!received.lock().unwrap().iter().any(|l| l.starts_with("M6")), "M6 must not be sent");
        ev.lock().unwrap().retain(|(n, _)| n != "machine-job-toolchange");
        m.resume_job().unwrap();
        let tc = wait_for(&ev, "machine-job-toolchange", 5).expect("second tool change");
        assert!(tc.contains("\"tool\":7"), "{}", tc);
        m.resume_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("done");
        assert!(done.contains("\"aborted\":false"));
        assert!(received.lock().unwrap().iter().any(|l| l == "G1 X9 Y9"));
        m.shutdown();
    }

    #[test]
    fn error_pauses_job() {
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: Arc::new(Mutex::new(Vec::new())), error_on: Some("G1 X3.123 Y3.456 F1000".into()), silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        m.start_job(job(50)).unwrap();
        // „job“, oder schon „wait“, wenn die Fehler-Antwort des Schein-Boards schneller war: Handbefehle bleiben gesperrt
        assert!(m.hand_ready().is_err());
        let err = wait_for(&ev, "machine-job-error", 5).expect("error event");
        assert!(err.contains("\"code\":20"), "{}", err);
        assert!(err.contains("X3.123"));
        thread::sleep(Duration::from_millis(400));
        // die Maschine hält an und fährt nicht noch alles aus ihrem Puffer
        let last = ev.lock().unwrap().iter().rev().find(|(n, _)| n == "machine-status").map(|(_, j)| j.clone()).unwrap();
        assert!(last.contains("\"Hold\""), "{}", last);
        assert!(wait_for(&ev, "machine-job-done", 1).is_none(), "paused job must not finish");
        assert!(m.send_line("$X").is_ok(), "manual commands allowed while paused");
        m.resume_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("done");
        assert!(done.contains("\"errors\":1"), "{}", done);
        m.shutdown();
    }

    #[test]
    fn stop_job_holds_then_resets() {
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: Arc::new(Mutex::new(Vec::new())), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        m.start_job(job(5000)).unwrap();
        thread::sleep(Duration::from_millis(150));
        assert!(m.send_line("G0 X0").is_err(), "manual blocked while running");
        m.stop_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("done");
        assert!(done.contains("\"aborted\":true"), "{}", done);
        // nach Stopp ist die Zählung leer -> neue Befehle gehen sofort
        thread::sleep(Duration::from_millis(100));
        assert!(m.send_line("$$").is_ok());
        m.shutdown();
    }

    /// „Weiter“ gleich nach dem Stopp: kein „~“, die Maschine bremst zu Ende und wird zurückgesetzt
    #[test]
    fn resume_during_a_stop_does_nothing() {
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: Arc::new(Mutex::new(Vec::new())), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        m.start_job(job(5000)).unwrap();
        thread::sleep(Duration::from_millis(150));
        let t0 = Instant::now();
        m.stop_job().unwrap();
        m.resume_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("done");
        assert!(done.contains("\"aborted\":true"), "{}", done);
        assert!(t0.elapsed() < Duration::from_millis(1500), "der Halt wurde aufgehoben: {:?}", t0.elapsed());
        m.shutdown();
    }

    /// Gedrückt halten zum Fahren: ein Schritt, der beim Loslassen noch auf Platz im Puffer wartet,
    /// darf nach dem Jog-Abbruch nicht mehr beim Board ankommen
    #[test]
    fn jog_cancel_drops_waiting_jog_step() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: received.clone(), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        // Board arbeitet nichts ab -> der Puffer (128 Zeichen) läuft voll
        m.realtime(RT_HOLD).unwrap();
        thread::sleep(Duration::from_millis(50));
        let step = "$J=G21 G91 X0.500 F3000"; // 24 Zeichen mit Zeilenende
        for _ in 0..5 { m.send_line(step).unwrap(); }
        // der sechste passt nicht mehr und wartet
        let m2 = m.clone();
        let waiting = thread::spawn(move || m2.send_line(step));
        thread::sleep(Duration::from_millis(100));
        m.realtime(RT_JOG_CANCEL).unwrap();
        m.realtime(RT_RESUME).unwrap(); // jetzt wird wieder Platz frei
        assert_eq!(waiting.join().unwrap(), Err("jog cancelled".to_string()));
        thread::sleep(Duration::from_millis(100));
        let got = received.lock().unwrap().clone();
        let cancel_at = got.iter().position(|l| l == "<jog-cancel>").expect("0x85 sent");
        assert!(!got[cancel_at..].iter().any(|l| l.starts_with("$J=")), "{:?}", got);
        assert_eq!(got.iter().filter(|l| l.starts_with("$J=")).count(), 5);
        // eine neue Fahrt nach dem Abbruch geht ganz normal
        assert!(m.send_line(step).is_ok());
        // andere Zeilen sind vom Abbruch nicht betroffen
        assert!(m.send_line("$$").is_ok());
        m.shutdown();
    }

    #[test]
    fn lost_answer_does_not_shift_later_answers() {
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: Arc::new(Mutex::new(Vec::new())), error_on: None, silent_on: Some("$I".into()) });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        let id_i = m.send_line("$I").unwrap();
        thread::sleep(Duration::from_millis(100));
        // solange die verlorene Antwort noch "aussteht", bekommt die nächste Zeile ihr "ok" unter falscher Nummer …
        // … aber nach STALE_MANUAL wird aufgeräumt und danach stimmt alles wieder
        thread::sleep(STALE_MANUAL + Duration::from_millis(600));
        let timeouts: Vec<String> = ev.lock().unwrap().iter().filter(|(n, j)| n == "machine-line" && j.contains("timeout")).map(|(_, j)| j.clone()).collect();
        assert_eq!(timeouts.len(), 1, "{:?}", timeouts);
        assert!(timeouts[0].contains(&format!("\"id\":{}", id_i)));
        let id2 = m.send_line("$100=80").unwrap();
        let t0 = Instant::now();
        let mut ok_for_id2 = false;
        while t0.elapsed() < Duration::from_secs(2) && !ok_for_id2 {
            ok_for_id2 = ev.lock().unwrap().iter().any(|(n, j)| n == "machine-line" && j.contains("\"kind\":\"ok\"") && j.contains(&format!("\"id\":{}", id2)));
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ok_for_id2, "answer must carry the right id");
        assert_eq!(m.send_line("(nur Kommentar)").unwrap(), 0);
        m.shutdown();
    }

    /// Klassisches GRBL antwortet während der Referenzfahrt gar nicht: das lange Warten ist keine verlorene Antwort
    #[test]
    fn long_silent_homing_still_gets_its_ok() {
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: Arc::new(Mutex::new(Vec::new())), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        let id = m.send_line("$H").unwrap();
        let ok = format!("\"id\":{}", id);
        let t0 = Instant::now();
        let mut got = false;
        while t0.elapsed() < STALE_MANUAL + Duration::from_secs(4) && !got {
            got = ev.lock().unwrap().iter().any(|(n, j)| n == "machine-line" && j.contains("\"kind\":\"ok\"") && j.contains(&ok));
            thread::sleep(Duration::from_millis(20));
        }
        assert!(got, "homing must be confirmed");
        assert!(t0.elapsed() > STALE_MANUAL);
        assert!(!ev.lock().unwrap().iter().any(|(n, j)| n == "machine-line" && j.contains("timeout")));
        m.shutdown();
    }

    #[test]
    fn patch_cannot_touch_sent_lines() {
        let received = Arc::new(Mutex::new(Vec::new()));
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: received.clone(), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        let mut lines = job(3);
        lines.push("M0 (WECHSEL)".into()); // hält den Job an, damit nichts weiterläuft
        for i in 0..20 { lines.push(format!("G1 X{} Y1", i)); }
        let total = m.start_job(lines).unwrap();
        wait_for(&ev, "machine-job-toolchange", 5).expect("paused at M0");
        let floor = m.patch_floor().unwrap();
        assert_eq!(floor, 6 + PATCH_MARGIN); // 5 Zeilen + M0 sind "weg", dahinter der Abstand
        // gesendete oder zu nahe Zeilen: abgelehnt, nichts verändert
        assert_eq!(m.patch_job(2, 1, vec!["G0 X0".into()], total), Err("locked".into()));
        assert_eq!(m.patch_job(floor - 1, 1, vec!["G0 X0".into()], total), Err("locked".into()));
        assert_eq!(m.patch_job(floor, 0, vec!["(nur Kommentar)".into()], total), Err("empty line".into()));
        assert_eq!(m.patch_job(floor, 100, vec![], total), Err("range".into()));
        assert_eq!(m.patch_job(floor, 1, vec![], total + 1), Err("changed".into()));
        // erlaubt: eine Zeile ersetzen, eine löschen, zwei einfügen -> Zeilenzahl stimmt
        let t2 = m.patch_job(floor, 2, vec!["G1 X99 Y99 F500 (neu)".into(), "M0 (PAUSE)".into(), "G1 X98".into()], total).unwrap();
        assert_eq!(t2, total + 1);
        let t3 = m.patch_job(t2, 0, vec!["G0 Z5".into()], t2).unwrap(); // am Ende anhängen
        assert_eq!(t3, t2 + 1);
        // Fortschritt meldet die neue Gesamtzahl
        ev.lock().unwrap().clear();
        m.resume_job().unwrap();
        let p = wait_for(&ev, "machine-job-progress", 2).expect("progress");
        assert!(p.contains(&format!("\"total\":{}", t3)), "{}", p);
        // die eingefügte Pause hält an
        let tc = wait_for(&ev, "machine-job-toolchange", 5).expect("inserted M0");
        assert!(tc.contains("PAUSE"), "{}", tc);
        m.resume_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("done");
        assert!(done.contains(&format!("\"total\":{}", t3)), "{}", done);
        let rec = received.lock().unwrap().clone();
        // alte Zeilen vor dem Bereich unverändert gesendet, ersetzte nie
        assert!(rec.iter().any(|l| l == "G1 X0 Y1"));
        assert!(!rec.iter().any(|l| l == &format!("G1 X{} Y1", floor - 6)), "replaced line must not be sent");
        assert!(!rec.iter().any(|l| l == &format!("G1 X{} Y1", floor - 5)), "deleted line must not be sent");
        let pos = |s: &str| rec.iter().position(|l| l == s).unwrap_or_else(|| panic!("{} missing", s));
        assert!(pos("G1 X99 Y99 F500") < pos("G1 X98"));
        assert_eq!(rec.last().unwrap(), "G0 Z5");
        // alle Zeilen außer den zwei M0 wurden genau einmal gesendet
        assert_eq!(rec.len(), t3 - 2);
        m.shutdown();
    }

    #[test]
    fn patch_without_job_or_while_stopping() {
        let (r, w) = spawn_board(Board { max_used: Arc::new(Mutex::new(0)), received: Arc::new(Mutex::new(Vec::new())), error_on: None, silent_on: None });
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).unwrap();
        assert_eq!(m.patch_job(0, 0, vec!["G0 X0".into()], 0), Err("no job".into()));
        assert!(m.patch_floor().is_none());
        let total = m.start_job(job(5000)).unwrap();
        m.stop_job().unwrap();
        assert_eq!(m.patch_job(4000, 1, vec![], total), Err("stopping".into()));
        wait_for(&ev, "machine-job-done", 5).expect("done");
        m.shutdown();
    }

    #[test]
    fn json_escape() {
        assert_eq!(jstr("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
        assert_eq!(jnum(Some(1.23456)), "1.235");
        assert_eq!(jnum(None), "null");
    }

    // ------------------------------------------------------------ job from the SD card

    /// A Grbl_ESP32 board running files from its card: `steps` status reports long (0 = there is no file), and when
    /// connecting `already` runs. Every line that comes while a file runs is noted as "BAD …".
    fn spawn_card_board(steps: u32, already: bool, fail: bool) -> (Box<dyn Read + Send>, Box<dyn Write + Send>, Arc<Mutex<Vec<String>>>) {
        let (to_tx, to_rx) = channel::<u8>();
        let (from_tx, from_rx) = channel::<u8>();
        let log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        thread::spawn(move || {
            let send = |s: &str| for b in s.bytes() { let _ = from_tx.send(b); };
            let (mut line, mut left, mut hold) = (Vec::new(), if already { steps } else { 0 }, false);
            while let Ok(b) = to_rx.recv() {
                match b {
                    b'?' => {
                        if left > 0 {
                            let st = if hold { "Hold:0" } else { left -= 1; "Run" };
                            send(&format!("<{st}|MPos:1.000,2.000,3.000|FS:0,0|SD:{:.2},/cnccraft.nc>\r\n", 100.0 - left as f64 * 100.0 / steps as f64));
                            if left == 0 && fail { send("error:33 in SD file at line 7\r\n"); }
                        } else {
                            send("<Idle|MPos:1.000,2.000,3.000|FS:0,0>\r\n");
                        }
                    }
                    b'!' => { hold = true; l2.lock().unwrap().push("!".into()); }
                    b'~' => { hold = false; l2.lock().unwrap().push("~".into()); }
                    0x18 => { left = 0; hold = false; l2.lock().unwrap().push("reset".into()); send("\r\nGrbl 1.3a ['$' for help]\r\n"); }
                    b'\n' => {
                        let l = String::from_utf8_lossy(&line).to_string();
                        line.clear();
                        if left > 0 { l2.lock().unwrap().push(format!("BAD {l}")); continue; }
                        l2.lock().unwrap().push(l.clone());
                        if l.starts_with("[ESP220]") && steps > 0 { left = steps; } else { send("ok\r\n"); }
                    }
                    b => line.push(b),
                }
            }
        });
        (Box::new(FakeReader { rx: from_rx }), Box::new(FakeWriter { tx: to_tx }), log)
    }

    fn last_of(ev: &Arc<Mutex<Vec<(String, String)>>>, name: &str) -> String {
        ev.lock().unwrap().iter().rev().find(|(n, _)| n == name).map(|(_, j)| j.clone()).unwrap_or_default()
    }

    #[test]
    fn card_job_runs_on_the_board_and_blocks_everything_else() {
        let (r, w, log) = spawn_card_board(8, false, false);
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.run_card("[ESP220]/cnccraft.nc", 500).unwrap();
        assert!(m.has_job());
        assert_eq!(m.run_card("[ESP220]/cnccraft.nc", 500), Err("busy".into()));
        assert_eq!(m.start_job(job(3)), Err("busy".into()));
        assert_eq!(m.begin_upload(), Err("busy".into()));
        thread::sleep(Duration::from_millis(700));
        assert_eq!(m.send_line("G0 X10"), Err("job running".into()));
        let p = last_of(&ev, "machine-job-progress");
        assert!(p.contains("\"card\":\"ours\"") && p.contains("\"total\":500"), "{p}");
        let done = wait_for(&ev, "machine-job-done", 6).expect("done");
        assert!(done.contains("\"aborted\":false") && done.contains("\"acked\":500"), "{done}");
        assert!(!m.has_job());
        m.send_line("G0 X10").unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(*log.lock().unwrap(), vec!["[ESP220]/cnccraft.nc".to_string(), "G0 X10".to_string()]);
        m.shutdown();
    }

    #[test]
    fn card_job_pauses_and_stops() {
        let (r, w, log) = spawn_card_board(100, false, false);
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.run_card("[ESP220]/cnccraft.nc", 500).unwrap();
        thread::sleep(Duration::from_millis(500));
        m.pause_job().unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(last_of(&ev, "machine-job-progress").contains("\"paused\":true"));
        m.resume_job().unwrap();
        thread::sleep(Duration::from_millis(500));
        assert!(last_of(&ev, "machine-job-progress").contains("\"paused\":false"));
        m.stop_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("stopped");
        assert!(done.contains("\"aborted\":true") && done.contains("stopped"), "{done}");
        assert!(!m.has_job());
        // feed hold first, then the reset that closes the file (sent before "done"; the simulated board reads it in its own
        // thread, under load a little later)
        let sent = Instant::now();
        while log.lock().unwrap().last().is_none_or(|l| l != "reset") && sent.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(log.lock().unwrap()[1..], ["!".to_string(), "~".to_string(), "!".to_string(), "reset".to_string()]);
        m.shutdown();
    }

    #[test]
    fn card_job_found_when_connecting_is_not_disturbed() {
        let (r, w, log) = spawn_card_board(6, true, false);
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        m.wait_for_state();
        // the window asks the board at once – that would disturb the running file
        assert_eq!(m.send_line("$I"), Err("job running".into()));
        assert!(wait_for(&ev, "machine-job-progress", 2).expect("taken over").contains("\"card\":\"found\""));
        assert!(wait_for(&ev, "machine-job-done", 6).expect("done").contains("\"aborted\":false"));
        m.send_line("$I").unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(*log.lock().unwrap(), vec!["$I".to_string()]);
        m.shutdown();
    }

    #[test]
    fn card_job_that_fails_or_never_starts_is_reported() {
        let (r, w, _) = spawn_card_board(4, false, true);
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.run_card("[ESP220]/cnccraft.nc", 500).unwrap();
        let done = wait_for(&ev, "machine-job-done", 6).expect("done");
        assert!(done.contains("\"aborted\":true") && done.contains("\"reason\":\"card\""), "{done}");
        m.shutdown();
        let (r, w, _) = spawn_card_board(0, false, false);
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.run_card("[ESP220]/cnccraft.nc", 500).unwrap();
        let done = wait_for(&ev, "machine-job-done", 8).expect("done");
        assert!(done.contains("cardstart"), "{done}");
        m.shutdown();
    }

    // ------------------------------------------------------------ check mode ($C, checkmode.rs)

    /// How the simulated board answers `$C`
    #[derive(Clone, Copy, PartialEq)]
    enum CheckBoard {
        /// like GRBL: Idle -> Check with ok, Check -> reset
        Normal,
        /// `$C` refused with this error (GRBL: error:8 when not idle)
        Refuse(i32),
        /// ok, but the status never says "Check" (a firmware that ignores it)
        NoCheckState,
        /// leaves check mode by itself after this many lines (and goes on as Idle)
        DropsOutAfter(usize),
    }

    /// A GRBL board with check mode. Log: "$C", every line as "check <line>" (in check mode) or "MOVE <line>" (it would
    /// move!), "status <state>" when it first reports another state, "reset".
    fn spawn_check_board(kind: CheckBoard, error_on: &'static str) -> (Box<dyn Read + Send>, Box<dyn Write + Send>, Arc<Mutex<Vec<String>>>) {
        let (to_tx, to_rx) = channel::<u8>();
        let (from_tx, from_rx) = channel::<u8>();
        let log: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let l2 = log.clone();
        thread::spawn(move || {
            let send = |s: &str| for b in s.bytes() { let _ = from_tx.send(b); };
            send("Grbl 1.1h ['$' for help]\r\n");
            let (mut line, mut state, mut reported, mut in_check) = (Vec::new(), "Idle", "Idle", 0usize);
            while let Ok(b) = to_rx.recv() {
                match b {
                    b'?' => {
                        if state != reported { l2.lock().unwrap().push(format!("status {state}")); reported = state; }
                        send(&format!("<{state}|MPos:0.000,0.000,0.000|FS:0,0>\r\n"));
                    }
                    b'!' => l2.lock().unwrap().push("!".into()),
                    0x18 => { state = "Idle"; l2.lock().unwrap().push("reset".into()); send("\r\nGrbl 1.1h ['$' for help]\r\n"); }
                    b'\n' => {
                        let l = String::from_utf8_lossy(&line).to_string();
                        line.clear();
                        if l == "$C" {
                            l2.lock().unwrap().push(l);
                            match (kind, state) {
                                (CheckBoard::Refuse(c), _) => send(&format!("error:{c}\r\n")),
                                (_, "Check") => { send("[MSG:Disabled]\r\nok\r\n"); state = "Idle"; send("\r\nGrbl 1.1h ['$' for help]\r\n"); }
                                (CheckBoard::NoCheckState, _) => send("ok\r\n"),
                                _ => { state = "Check"; send("[MSG:Enabled]\r\nok\r\n"); }
                            }
                            continue;
                        }
                        if state == "Check" {
                            l2.lock().unwrap().push(format!("check {l}"));
                            in_check += 1;
                            if let CheckBoard::DropsOutAfter(n) = kind { if in_check >= n { state = "Idle"; } }
                        } else {
                            l2.lock().unwrap().push(format!("MOVE {l}"));
                        }
                        send(if l == error_on { "error:20\r\n" } else { "ok\r\n" });
                    }
                    b => line.push(b),
                }
            }
        });
        (Box::new(FakeReader { rx: from_rx }), Box::new(FakeWriter { tx: to_tx }), log)
    }

    fn checked_job() -> Vec<String> {
        let mut v = job(30);
        v.insert(2, "M3 S12000 (spindle)".into());
        v.insert(10, "M5".into());
        v.insert(11, "M0 (TOOL CHANGE 2: 6 mm)".into());
        v.insert(12, "M6 T2".into());
        v.insert(13, "G1 X1 Y2 G7 (unsupported)".into());
        v.push("M30".into());
        v
    }

    #[test]
    fn check_run_enters_check_mode_before_the_first_line_and_leaves_it() {
        let (r, w, log) = spawn_check_board(CheckBoard::Normal, "G1 X1 Y2 G7");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        let lines = checked_job();
        let n = m.check_job(lines.clone()).unwrap();
        assert_eq!(n, lines.len());
        let done = wait_for(&ev, "machine-job-done", 10).expect("done");
        assert!(done.contains("\"aborted\":false") && done.contains("\"check\":{\"left\":true,\"count\":1,"), "{done}");
        assert!(done.contains("\"index\":13,\"code\":20,\"line\":\"G1 X1 Y2 G7\""), "{done}");
        // an error in a check run is collected, it does not pause the job and opens no question
        assert!(!ev.lock().unwrap().iter().any(|(n, _)| n == "machine-job-error"));
        let got = log.lock().unwrap().clone();
        // first $C, then every job line in check mode – none would move; then $C again (the board restarts)
        assert_eq!(got.first().map(String::as_str), Some("$C"));
        assert!(!got.iter().any(|l| l.starts_with("MOVE")), "{got:?}");
        assert_eq!(got.iter().filter(|l| l.starts_with("check ")).count(), lines.len() - 2, "all but M0/M6");
        assert!(!got.iter().any(|l| l == "check M0" || l == "check M6 T2"), "tool change is not sent: {got:?}");
        // the board reported "Check" before the first line went out
        let confirmed = got.iter().position(|l| l == "status Check").expect("status Check");
        let first = got.iter().position(|l| l.starts_with("check ")).expect("lines");
        assert!(confirmed < first, "{got:?}");
        assert_eq!(got.iter().filter(|l| *l == "$C").count(), 2);
        assert_eq!(got.iter().filter(|l| !l.starts_with("status")).last().map(String::as_str), Some("$C"));
        // the restart after leaving is the expected end, not a "reboot" abort
        thread::sleep(Duration::from_millis(400));
        assert_eq!(ev.lock().unwrap().iter().filter(|(n, _)| n == "machine-job-done").count(), 1);
        assert!(!m.has_job());
        m.send_line("G0 X1").unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(log.lock().unwrap().last().map(String::as_str), Some("MOVE G0 X1"));
        m.shutdown();
    }

    #[test]
    fn check_run_sends_nothing_without_confirmation() {
        // refused: error:8
        let (r, w, log) = spawn_check_board(CheckBoard::Refuse(8), "");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        assert_eq!(m.check_job(checked_job()), Err("enter:8".into()));
        thread::sleep(Duration::from_millis(300));
        assert_eq!(*log.lock().unwrap(), vec!["$C".to_string()]);
        assert!(!m.has_job());
        assert!(wait_for(&ev, "machine-job-done", 1).is_none());
        m.shutdown();
        // ok, but never "Check" in the status: after 2 s nothing more is sent
        let (r, w, log) = spawn_check_board(CheckBoard::NoCheckState, "");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        let t0 = Instant::now();
        assert_eq!(m.check_job(checked_job()), Err("timeout".into()));
        assert!(t0.elapsed() >= checkmode::CONFIRM);
        thread::sleep(Duration::from_millis(300));
        assert_eq!(*log.lock().unwrap(), vec!["$C".to_string()]);
        m.shutdown();
        // lines that would act even in check mode: nothing at all goes out
        let (r, w, log) = spawn_check_board(CheckBoard::Normal, "");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        assert_eq!(m.check_job(vec!["G21".into(), "G10 L20 P0 X0".into()]), Err("refused:1:offset".into()));
        assert_eq!(m.check_job(vec!["G0 X1".into(), "$H".into()]), Err("refused:1:sys".into()));
        thread::sleep(Duration::from_millis(100));
        m.shutdown();
        assert!(log.lock().unwrap().is_empty(), "{:?}", log.lock().unwrap());
    }

    #[test]
    fn a_normal_job_does_not_start_in_check_mode() {
        let (r, w, log) = spawn_check_board(CheckBoard::Normal, "");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        // `$C` typed by hand: the board is in check mode
        m.send_line("$C").unwrap();
        let t0 = Instant::now();
        while m.sh.inner.lock().unwrap().state != "Check" {
            assert!(t0.elapsed() < Duration::from_secs(3), "no Check state");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(m.start_job(job(5)), Err("checkmode".into()));
        thread::sleep(Duration::from_millis(300));
        m.shutdown();
        assert!(!log.lock().unwrap().iter().any(|l| l.starts_with("check ") || l.starts_with("MOVE ")), "{:?}", log.lock().unwrap());
    }

    #[test]
    fn stop_during_a_check_run_resets_at_once() {
        let (r, w, log) = spawn_check_board(CheckBoard::Normal, "");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.check_job(job(400000)).unwrap();
        thread::sleep(Duration::from_millis(300));
        let t0 = Instant::now();
        m.stop_job().unwrap();
        let done = wait_for(&ev, "machine-job-done", 5).expect("stopped");
        assert!(t0.elapsed() < Duration::from_millis(1500), "no waiting for a hold that check mode ignores");
        assert!(done.contains("\"aborted\":true") && done.contains("\"reason\":\"stopped\"") && done.contains("\"check\":{\"left\":true"), "{done}");
        thread::sleep(Duration::from_millis(300));
        let got = log.lock().unwrap().clone();
        assert!(got.iter().any(|l| l == "reset"));
        assert!(!got.iter().any(|l| l.starts_with("MOVE")), "{got:?}");
        assert!(!m.has_job());
        m.shutdown();
    }

    #[test]
    fn check_run_stops_when_the_board_leaves_check_mode() {
        let (r, w, log) = spawn_check_board(CheckBoard::DropsOutAfter(40), "");
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.check_job(job(20000)).unwrap();
        let done = wait_for(&ev, "machine-job-done", 6).expect("stopped");
        assert!(done.contains("\"reason\":\"checklost\""), "{done}");
        thread::sleep(Duration::from_millis(200));
        let got = log.lock().unwrap().clone();
        // after the board said "Idle" not one more line goes out (only what was already on its way)
        let seen = got.iter().position(|l| l == "status Idle").expect("reported Idle");
        let after = got[seen..].iter().filter(|l| l.starts_with("MOVE")).count();
        assert!(after <= 5, "{after} lines after the state changed: {got:?}");
        assert!(got.iter().any(|l| l == "reset"));
        m.shutdown();
    }

    #[test]
    fn nothing_reaches_the_board_while_a_file_is_written() {
        let (r, w, log) = spawn_card_board(0, false, false);
        let (emit, ev) = collect();
        let m = Machine::start(r, w, emit);
        wait_for(&ev, "machine-status", 2).expect("status");
        m.begin_upload().unwrap();
        assert_eq!(m.send_line("G0 X1"), Err("busy".into()));
        assert_eq!(m.start_job(job(2)), Err("busy".into()));
        m.end_upload();
        m.send_line("G0 X1").unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(*log.lock().unwrap(), vec!["G0 X1".to_string()]);
        m.shutdown();
    }
}
