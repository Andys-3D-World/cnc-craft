//! REITER „EINSTELLUNGEN ($$)“ IM PROBESTÜCK – wie src-ui/settingsh.rs (Ablauf) und src-ui/settingsw.rs (Seite).
//!
//! Lesen ($$), Felder ändern (gleiche Prüfung wie field_change), Schreiben nach Rückfrage ($n=v, je 4 s Wartezeit, danach
//! zurücklesen und unsichere Werte prüfen), Verwerfen, Sichern in eine Textdatei, Wiederherstellen aus einer Datei (nur als
//! Änderung, geschrieben wird erst mit „Schreiben“), Schritte/mm-Rechner (Fahrt nur nach Rückfrage, $J= mit F500) und
//! Werkseinstellung ($RST=$ / # / *, Fenster, Rückfrage, auf Wunsch vorher sichern). Dazu „$32/$30 schreiben“ des
//! Maschinen-Assistenten (apply_machine in mwflow.rs; FluidNC: nichts schicken, nur sagen).
//!
//! Sicherheit: geschickt wird nur in einem eigenen Faden über `Pio` (probeio.rs) und nur ohne Job und ohne anderen Ablauf;
//! ein Stopp, Reset oder Trennen beendet die Reihe (send_and_wait gibt dann -2 zurück, danach geht nichts mehr hinaus).
//! WLAN-Passwörter ($52/$54, grblHAL $75/$77) stehen nur verdeckt im Feld; geschrieben werden sie wie in der App.
//!
//! grblHAL-Beschreibungen ($EG/$ES/$ESG) und die Karte „Board-Info“ ($I): sphal.rs. Anders als die App: Schreiben geht
//! nur ohne Job (die App erlaubt es auch bei pausiertem Job).
use crate::lathewin::parse_float;
use crate::probeio::Pio;
use crate::texts::{plain, Texts};
use crate::theme::{self, W};
use crate::theme::{ACCENT, DANGER, DIM, MUTED, TEXT, WARNING};
use crate::App;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Stroke, UiBuilder};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

#[derive(Clone, Copy)]
pub struct Def {
    pub n: u32,
    pub kind: &'static str,
    pub unit: Option<&'static str>,
    pub group: &'static str,
    pub opts: &'static [u32],
}
const fn d(n: u32, kind: &'static str, unit: Option<&'static str>, group: &'static str) -> Def {
    Def { n, kind, unit, group, opts: &[] }
}
const fn e(n: u32, opts: &'static [u32]) -> Def {
    Def { n, kind: "enum", unit: None, group: "mks", opts }
}
const O3: &[u32] = &[0, 1, 2];
/// wie DEFS in settingsh.rs
pub const DEFS: [Def; 41] = [
    d(0, "int", Some("µs"), "motor"),
    d(1, "int", Some("ms"), "motor"),
    d(2, "mask", None, "motor"),
    d(3, "mask", None, "motor"),
    d(4, "bool", None, "motor"),
    d(5, "bool", None, "limits"),
    d(6, "bool", None, "motor"),
    d(10, "int", None, "general"),
    d(11, "float", Some("mm"), "general"),
    d(12, "float", Some("mm"), "general"),
    d(13, "bool", None, "general"),
    d(20, "bool", None, "limits"),
    d(21, "bool", None, "limits"),
    d(22, "bool", None, "limits"),
    d(23, "mask", None, "limits"),
    d(24, "float", Some("mm/min"), "limits"),
    d(25, "float", Some("mm/min"), "limits"),
    d(26, "int", Some("ms"), "limits"),
    d(27, "float", Some("mm"), "limits"),
    d(30, "float", Some("S"), "spindle"),
    d(31, "float", Some("S"), "spindle"),
    d(32, "bool", None, "spindle"),
    d(40, "bool", None, "mks"),
    d(41, "bool", None, "mks"),
    e(42, O3),
    e(43, O3),
    e(44, O3),
    e(45, O3),
    e(46, &[1, 2]),
    d(47, "bool", None, "mks"),
    e(48, O3),
    e(50, &[0, 1, 2, 3]),
    d(51, "text", None, "mks"),
    d(52, "text", None, "mks"),
    d(53, "text", None, "mks"),
    d(54, "text", None, "mks"),
    d(453, "float", Some("mm"), "mks"),
    d(454, "float", Some("mm"), "mks"),
    d(455, "float", Some("mm"), "mks"),
    d(456, "float", Some("mm/min"), "mks"),
    d(457, "float", Some("mm/min"), "mks"),
];
const AXIS_BASE: [u32; 4] = [100, 110, 120, 130];
const AXIS_UNITS: [&str; 4] = ["steps/mm", "mm/min", "mm/s²", "mm"];
const AXES: [&str; 6] = ["X", "Y", "Z", "A", "B", "C"];
const GROUPS: [&str; 5] = ["limits", "spindle", "motor", "general", "mks"];
/// Wartezeiten wie in settingsh.rs (sendAndWait)
const READ_MS: f64 = 8000.0;
const WRITE_MS: f64 = 4000.0;

// ------------------------------------------------------------------------------------------------ Rechnungen (wie settingsh.rs)

/// `parseInt(s, 10)`
pub fn parse_int(t: &str) -> f64 {
    let t = t.trim_start();
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => (-1.0, &t[1..]),
        Some(b'+') => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits.parse::<f64>().unwrap_or(f64::NAN)
}
/// ToInt32
fn to_i32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let t = x.trunc() % 4294967296.0;
    let t = if t < 0.0 { t + 4294967296.0 } else { t };
    (t as u64 as u32) as i32
}
/// `parseInt(v, 10) || 0` als Ganzzahl für Bit-Rechnungen
pub fn bits_of(v: &str) -> i32 {
    to_i32(parse_int(v))
}
fn key_num(k: &str) -> f64 {
    parse_int(&k.chars().skip(1).collect::<String>())
}
/// nach Nummer sortiert (Array.sort mit a-b, stabil)
pub fn sort_keys(mut keys: Vec<String>) -> Vec<String> {
    keys.sort_by(|a, b| {
        let d = key_num(a) - key_num(b);
        if d < 0.0 {
            std::cmp::Ordering::Less
        } else if d > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    keys
}
/// Wert zum Vergleichen: Zahl → String(Zahl), sonst getrimmt
pub fn normalize(v: &str) -> String {
    let n = parse_float(v);
    if n.is_finite() {
        crate::jsmath::js_num(n)
    } else {
        v.trim().to_string()
    }
}
/// Änderung merken – oder vergessen, wenn sie dem Wert der Maschine entspricht (set_edit)
pub fn set_edit(settings: &HashMap<String, String>, edits: &mut BTreeMap<String, String>, key: &str, value: &str) {
    if settings.get(key).is_some_and(|o| normalize(o) == normalize(value)) {
        edits.remove(key);
    } else {
        edits.insert(key.to_string(), value.to_string());
    }
}
/// Neuer Wert eines Feldes (field_change): None = Eingabe ungültig, das Feld zeigt wieder den alten Wert
pub fn field_value(kind: &str, value: &str, checked: bool, bit: u32, cur: &str) -> Option<String> {
    match kind {
        "bool" => Some(if checked { "1" } else { "0" }.into()),
        "enum" => Some(value.to_string()),
        "text" => {
            let v = value.trim();
            (!v.is_empty()).then(|| v.to_string())
        }
        "mask" => {
            let m = bits_of(cur);
            let b = 1i32 << (bit & 31);
            Some((if checked { m | b } else { m & !b }).to_string())
        }
        _ => {
            let v = value.trim().replacen(',', ".", 1);
            (!v.is_empty() && parse_float(&v).is_finite()).then_some(v)
        }
    }
}
/// Zeile einer Sicherung: /^(\$\d+)\s*=\s*([-\d.]+)/ nach trim (restore_line)
pub fn restore_line(line: &str) -> Option<(String, String)> {
    let c: Vec<char> = line.trim().chars().collect();
    if c.first() != Some(&'$') {
        return None;
    }
    let mut i = 1;
    while i < c.len() && c[i].is_ascii_digit() {
        i += 1;
    }
    if i == 1 {
        return None;
    }
    let key: String = c[..i].iter().collect();
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    if c.get(i) != Some(&'=') {
        return None;
    }
    i += 1;
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    let st = i;
    while i < c.len() && (c[i] == '-' || c[i] == '.' || c[i].is_ascii_digit()) {
        i += 1;
    }
    (i > st).then(|| (key, c[st..i].iter().collect()))
}
/// Inhalt der Sicherungsdatei (backup_inner)
pub fn backup_text(settings: &HashMap<String, String>, firmware: &str, version: &str, now: &str) -> String {
    let keys = sort_keys(settings.keys().cloned().collect());
    let mut text = format!("; CNC Craft – {firmware} {version} – {now}\n");
    text += &keys.iter().map(|k| format!("{k}={}", settings[k])).collect::<Vec<_>>().join("\n");
    text.push('\n');
    text
}
/// Rechner: neuer Schritte/mm-Wert (auf 3 Stellen) oder nichts
pub fn calc_steps(old: f64, target: f64, measured: f64) -> Option<f64> {
    (old > 0.0 && target > 0.0 && measured > 0.0).then(|| ((old * target / measured) * 1000.0 + 0.5).floor() / 1000.0)
}
/// Fahrt des Rechners (calc_move)
pub fn calc_move_line(axis: &str, d: f64) -> String {
    format!("$J=G21 G91 {axis}{} F500", crate::jsmath::js_num(d))
}
/// Was der Assistent schreibt (apply_machine): Laser $32=1 und $30=S-Max, sonst $32=0
pub fn wizard_lines(kind: &str, s_max: &str) -> Vec<(&'static str, String)> {
    if kind == "laser" {
        vec![("$32", "1".into()), ("$30", s_max.to_string())]
    } else {
        vec![("$32", "0".into())]
    }
}

/// Firmware getrennt: (Name, Version) aus "grblHAL 1.1f" (machine.firmware / machine.version der App)
/// Steuerung ohne $$-Werte (model in src-ui/settingsh.rs): Text-Präfix ("sp.k40" …) und Erklärung mit Board/Version.
/// None = GRBL-Familie oder nicht verbunden. Die Version ist hier nur Text (nie HTML)
pub fn protocol_card(tx: &Texts, connected: bool, proto: &str, version: &str) -> Option<(&'static str, String)> {
    if !connected {
        return None;
    }
    let ver_or = |d: &str| if version.is_empty() { d.to_string() } else { version.to_string() };
    match proto {
        "k40" => Some(("sp.k40", tx.tv("sp.k40.text", &[("board", ver_or("M2"))]))),
        "marlin" => Some(("sp.marlin", tx.tv("sp.marlin.text", &[("v", ver_or("?"))]))),
        "ruida" => Some(("sp.ruida", tx.tv("sp.ruida.text", &[("card", ver_or("?"))]))),
        _ => None,
    }
}

pub fn fw_parts(fw: Option<&str>) -> (String, String) {
    let f = fw.unwrap_or("");
    match f.split_once(' ') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (f.to_string(), String::new()),
    }
}

/// Stand, aus dem die Seite gebaut wird
pub struct View<'a> {
    pub settings: &'a HashMap<String, String>,
    pub edits: &'a BTreeMap<String, String>,
    /// erster Teil von machine.firmware ("grblHAL", "FluidNC", "Grbl" …)
    pub fw: &'a str,
}
impl View<'_> {
    pub fn is_hal(&self) -> bool {
        self.fw == "grblHAL"
    }
    fn mks_key(k: &str) -> bool {
        DEFS.iter().any(|d| d.group == "mks" && format!("${}", d.n) == k)
    }
    fn known(k: &str) -> bool {
        DEFS.iter().any(|d| format!("${}", d.n) == k) || AXIS_BASE.iter().any(|b| (0..AXES.len()).any(|i| format!("${}", b + i as u32) == k))
    }
    pub fn is_known(&self, k: &str) -> bool {
        Self::known(k) && !(self.is_hal() && Self::mks_key(k))
    }
    /// WLAN-Passwörter nie offen zeigen: MKS $52/$54, grblHAL $75/$77
    pub fn is_secret(&self, key: &str) -> bool {
        if !self.is_hal() {
            return key == "$52" || key == "$54";
        }
        key == "$75" || key == "$77"
    }
    pub fn cur(&self, key: &str) -> String {
        self.edits.get(key).or_else(|| self.settings.get(key)).cloned().unwrap_or_default()
    }
    pub fn axis_count(&self) -> usize {
        let mut n = 3;
        for i in 3..AXES.len() {
            if self.settings.contains_key(&format!("${}", 100 + i)) {
                n = i + 1;
            }
        }
        n
    }
    pub fn edited(&self, k: &str) -> bool {
        self.edits.contains_key(k)
    }
    /// Gruppen, die gezeigt werden (MKS nur, wenn das Board solche Werte meldet, nie bei grblHAL)
    pub fn groups(&self) -> Vec<&'static str> {
        GROUPS
            .iter()
            .copied()
            .filter(|g| *g != "mks" || (!self.is_hal() && DEFS.iter().any(|d| d.group == "mks" && self.settings.contains_key(&format!("${}", d.n)))))
            .collect()
    }
    /// Werte ohne eigene Erklärung, nach Nummer
    pub fn others(&self) -> Vec<String> {
        sort_keys(self.settings.keys().filter(|k| !self.is_known(k)).cloned().collect())
    }
    /// Art des Feldes für einen unbekannten Wert
    pub fn other_kind(&self, k: &str) -> &'static str {
        if self.is_secret(k) {
            "password"
        } else if self.settings.get(k).is_some_and(|v| parse_float(v).is_finite()) {
            "float"
        } else {
            "text"
        }
    }
}

// ------------------------------------------------------------------------------------------------ Abläufe im eigenen Faden

/// Ergebnis eines Ablaufs
#[derive(Debug, PartialEq)]
pub enum Done {
    /// gelesen: Antwort „ok“ da?
    Read { ok: bool },
    /// geschrieben: (ok, fehlgeschlagen, Schlüssel ohne Änderung mehr)
    Write { ok: u32, failed: u32, clear: Vec<String> },
    /// Werkseinstellung: (Art, geklappt?)
    Reset { kind: String, ok: bool },
    /// Assistent: geschriebene Werte
    Wizard { wrote: Vec<(String, String)> },
    /// Rechner-Fahrt geschickt
    Move,
    /// grblHAL-Antworten auf $EG/$ES/$ESG
    Hal(Vec<String>),
}

fn err_of(tx: &Texts, code: i64) -> String {
    let k = format!("grbl.err.{code}");
    if tx.has_key(&k) {
        tx.t(&k)
    } else {
        tx.t("grbl.errUnknown")
    }
}

/// $$ lesen (read_all)
pub fn run_read(io: &Pio) -> Done {
    let a = io.send_and_wait("$$", READ_MS, false);
    Done::Read { ok: a.ok }
}

/// Änderungen schreiben (write_all): je Wert `$n=v`, dann zurücklesen; Werte ohne Antwort zählen, wenn sie danach stimmen
pub fn run_write(io: &Pio, edits: &BTreeMap<String, String>) -> Done {
    let keys = sort_keys(edits.keys().cloned().collect());
    let (mut ok, mut failed) = (0u32, 0u32);
    let mut clear = vec![];
    let mut unsure: Vec<(String, String)> = vec![];
    for key in keys {
        // ein Stopp, Reset oder Trennen beendet die Reihe: danach geht nichts mehr hinaus
        if io.stopped() {
            break;
        }
        let v = edits[&key].clone();
        let r = io.send_and_wait(&format!("{key}={v}"), WRITE_MS, false);
        if r.ok {
            ok += 1;
            clear.push(key);
        } else if r.code > 0 {
            failed += 1;
            io.log(io.tx.tv("sp.writeFailed", &[("key", key.clone()), ("v", v), ("text", err_of(&io.tx, r.code))]));
        } else {
            unsure.push((key, v));
        }
    }
    if !io.stopped() {
        io.send_and_wait("$$", READ_MS, false);
    }
    for (key, v) in unsure {
        if io.w.setting(&key).is_some_and(|now| normalize(&now) == normalize(&v)) {
            ok += 1;
            clear.push(key);
        } else {
            failed += 1;
            io.log(io.tx.tv("sp.writeFailed", &[("key", key), ("v", v), ("text", io.tx.t("sp.noAnswer"))]));
        }
    }
    io.log(io.tx.tv("sp.written", &[("ok", ok.to_string()), ("failed", failed.to_string())]));
    Done::Write { ok, failed, clear }
}

/// Werkseinstellung (factory_reset): `$RST=k`; danach (außer #) die alten Werte vergessen, kurz warten, neu lesen.
/// `clear` bittet die Oberfläche, die Werte zu vergessen; `cleared` meldet, dass es geschehen ist.
pub fn run_reset(io: &Pio, k: &str, clear: &AtomicBool, cleared: &AtomicBool) -> Done {
    let cmd = format!("$RST={k}");
    io.log(io.tx.tv("sp.rst.running", &[("cmd", cmd.clone())]));
    let r = io.send_and_wait(&cmd, READ_MS, false);
    if !r.ok && r.code > 0 {
        io.log(io.tx.tv("sp.rst.failed", &[("text", err_of(&io.tx, r.code))]));
        return Done::Reset { kind: k.into(), ok: false };
    }
    io.log(io.tx.t(if k == "#" { "sp.rst.doneOffsets" } else { "sp.rst.done" }));
    if k != "#" {
        clear.store(true, Ordering::SeqCst);
        let t0 = Instant::now();
        while !cleared.load(Ordering::SeqCst) && t0.elapsed().as_millis() < 2000 && !io.stopped() {
            io.sleep(10.0);
        }
        io.sleep(600.0);
        if io.connected() && !io.stopped() {
            io.send_and_wait("$$", READ_MS, false);
        }
    }
    Done::Reset { kind: k.into(), ok: true }
}

/// $32/$30 des Assistenten schreiben (apply_machine); FluidNC nimmt sie nicht an – dann nur der Hinweis
pub fn run_wizard(io: &Pio, kind: &str, s_max: &str, fw: &str) -> Done {
    let lines = wizard_lines(kind, s_max);
    if fw == "FluidNC" {
        let keys = lines.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ");
        io.log(io.tx.tv("mw.fluidnc", &[("keys", keys)]));
        return Done::Wizard { wrote: vec![] };
    }
    let mut wrote = vec![];
    for (key, v) in lines {
        if io.stopped() {
            break;
        }
        let a = io.send_and_wait(&format!("{key}={v}"), WRITE_MS, false);
        if a.ok {
            io.log(io.tx.tv("mw.wrote", &[("key", key.into()), ("v", v.clone())]));
            wrote.push((key.to_string(), v));
        } else {
            io.log(io.tx.tv("mw.writeFail", &[("key", key.into()), ("e", a.code.to_string())]));
        }
    }
    Done::Wizard { wrote }
}

// ------------------------------------------------------------------------------------------------ Zustand und Oberfläche

struct Job {
    rx: Receiver<String>,
    h: JoinHandle<Done>,
    clear: Arc<AtomicBool>,
    cleared: Arc<AtomicBool>,
}

#[derive(Clone)]
enum Ask {
    Write,
    Move(String, f64),
    /// Fenster „Werkseinstellung“: Art, sichern?
    Reset(&'static str, bool),
    /// Rückfrage nach dem Fenster
    ResetSure(&'static str, bool),
}

pub struct SetPage {
    pub edits: BTreeMap<String, String>,
    job: Option<Job>,
    /// fertig, wird im nächsten Bild ausgewertet (die letzten Zeilen der Maschine sind dann abgeholt)
    done: Option<Done>,
    ask: Option<Ask>,
    /// Eingabe in Text-/Zahlfeldern, bis das Feld verlassen wird
    bufs: HashMap<String, String>,
    calc_axis: String,
    calc_target: String,
    calc_measured: String,
    welcomes: u64,
    auto_read: Option<Instant>,
    auto_read_at: Option<Instant>,
    was_connected: bool,
    /// grblHAL-Beschreibungen (einmal je Verbindung geholt)
    pub hal: Option<crate::sphal::HalData>,
    hal_tried: bool,
}
impl Default for SetPage {
    fn default() -> Self {
        SetPage {
            edits: BTreeMap::new(),
            job: None,
            done: None,
            ask: None,
            bufs: HashMap::new(),
            calc_axis: "X".into(),
            calc_target: "100".into(),
            calc_measured: String::new(),
            welcomes: 0,
            auto_read: None,
            auto_read_at: None,
            was_connected: false,
            hal: None,
            hal_tried: false,
        }
    }
}
impl SetPage {
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.done.is_some()
    }
}

/// ein gezeichnetes Feld meldet: (Art, Wert, Haken, Bit)
pub(crate) struct Change(pub(crate) String, pub(crate) String, pub(crate) bool, pub(crate) u32);

impl App {
    /// Hand-Befehle erlaubt? Nur ohne Job und ohne anderen Ablauf
    pub(crate) fn sp_free(&self) -> bool {
        self.link.connected() && !self.link.has_job() && !self.probe.busy() && !self.runner.busy() && !self.b3.mac.running() && !self.sp.busy()
    }

    fn sp_fw(&self) -> (String, String) {
        fw_parts(self.link.firmware.as_deref())
    }

    /// einen Ablauf im eigenen Faden starten
    fn sp_spawn(&mut self, f: impl FnOnce(&Pio, &AtomicBool, &AtomicBool) -> Done + Send + 'static) -> bool {
        if !self.sp_free() {
            if self.link.has_job() {
                self.log(self.tx.t("m.why.job running"));
            }
            return false;
        }
        let Some(h) = self.link.handle() else { return false };
        let (tx, rx) = channel::<String>();
        let io = Pio::new(h, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
        }));
        let clear = Arc::new(AtomicBool::new(false));
        let cleared = Arc::new(AtomicBool::new(false));
        let (c1, c2) = (clear.clone(), cleared.clone());
        let h = std::thread::spawn(move || f(&io, &c1, &c2));
        self.sp.job = Some(Job { rx, h, clear, cleared });
        true
    }

    pub fn sp_read(&mut self) {
        self.sp_spawn(|io, _, _| run_read(io));
    }

    /// Assistent: $32/$30 schreiben (nur verbunden; sonst nichts)
    pub fn sp_wizard_write(&mut self, kind: String, s_max: String) {
        let fw = self.sp_fw().0;
        self.sp_spawn(move |io, _, _| run_wizard(io, &kind, &s_max, &fw));
    }

    /// jedes Bild: Meldungen, Ende, Verbinden/Trennen
    pub fn sp_poll(&mut self, ctx: &egui::Context) {
        let connected = self.link.connected();
        if !connected && self.sp.was_connected {
            // getrennt: Änderungen gehörten zur alten Verbindung
            self.sp.edits.clear();
            self.sp.bufs.clear();
            (self.sp.hal, self.sp.hal_tried) = (None, false);
        }
        self.sp.was_connected = connected;
        // grblHAL ohne Beschreibungen: einmal selbst nachladen (auto_load_hal; nur Idle/Alarm, nicht bei der Referenzfahrt)
        let state = self.link.watch.snap().state;
        let ready = (state.is_empty() || state == "Idle" || state == "Alarm") && self.link.home_state() != crate::mach::Home::Pending;
        if self.sp_fw().0 == "grblHAL" && !self.sp.hal_tried && self.sp.hal.is_none() && !self.link.settings.is_empty() && ready && self.sp_free() {
            self.sp.hal_tried = true;
            self.sp_spawn(|io, _, _| Done::Hal(crate::sphal::run_hal(io)));
        }
        // neu gemeldet (Verbinden, Reset): nach 0,7 s lesen, höchstens alle 5 s (welcome in settingsh.rs)
        if self.link.welcomes != self.sp.welcomes {
            self.sp.welcomes = self.link.welcomes;
            if self.sp.auto_read_at.is_none_or(|t| t.elapsed().as_millis() > 5000) {
                self.sp.auto_read_at = Some(Instant::now());
                self.sp.auto_read = Some(Instant::now());
            }
        }
        if let Some(t) = self.sp.auto_read {
            if t.elapsed().as_millis() >= 700 {
                self.sp.auto_read = None;
                if self.sp_free() {
                    self.sp_read();
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if let Some(d) = self.sp.done.take() {
            self.machine_poll(ctx);
            self.sp_finish(d);
        }
        if let Some(j) = &self.sp.job {
            let lines: Vec<String> = j.rx.try_iter().collect();
            if j.clear.swap(false, Ordering::SeqCst) {
                self.link.settings.clear();
                self.sp.edits.clear();
                j.cleared.store(true, Ordering::SeqCst);
            }
            let fin = j.h.is_finished();
            for l in lines {
                self.log(l);
            }
            if fin {
                let j = self.sp.job.take().unwrap();
                let rest: Vec<String> = j.rx.try_iter().collect();
                for l in rest {
                    self.log(l);
                }
                if let Ok(d) = j.h.join() {
                    self.sp.done = Some(d);
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn sp_finish(&mut self, d: Done) {
        match d {
            Done::Read { ok } => {
                let n = self.link.settings.len();
                self.log(if ok || n > 0 { self.tx.tv("sp.readOk", &[("n", n.to_string())]) } else { self.tx.t("sp.readFailed") });
            }
            Done::Write { clear, .. } => {
                for k in clear {
                    self.sp.edits.remove(&k);
                }
            }
            Done::Reset { ok, .. } => {
                if ok {
                    self.sp.edits.clear();
                }
            }
            Done::Wizard { wrote } => {
                for (k, v) in wrote {
                    self.link.settings.insert(k, v);
                }
            }
            Done::Move => {}
            Done::Hal(lines) => {
                let h = crate::sphal::HalData::from_lines(&lines);
                let n = h.settings.len();
                self.log(if n > 0 { self.tx.tv("sp.hal.loaded", &[("n", n.to_string())]) } else { self.tx.t("sp.hal.failed") });
                if n > 0 {
                    self.sp.hal = Some(h);
                }
            }
        }
    }

    fn sp_change(&mut self, key: &str, c: Change) {
        let cur = View { settings: &self.link.settings, edits: &self.sp.edits, fw: "" }.cur(key);
        if let Some(v) = field_value(&c.0, &c.1, c.2, c.3, &cur) {
            set_edit(&self.link.settings, &mut self.sp.edits, key, &v);
        }
        self.sp.bufs.remove(key);
    }

    fn sp_backup(&mut self) -> bool {
        let (fw, ver) = self.sp_fw();
        let fwl = if fw.is_empty() { "grbl".to_string() } else { fw.clone() }.to_lowercase();
        let Some(p) = rfd::FileDialog::new().set_title(self.tx.t("sp.backup")).add_filter("Text", &["txt", "nc"]).set_file_name(format!("grbl-settings-{fwl}.txt")).save_file() else {
            return false;
        };
        let text = backup_text(&self.link.settings, &fw, &ver, &crate::stockplate::now_iso());
        match std::fs::write(&p, text) {
            Ok(()) => {
                self.log(self.tx.tv("sp.backupSaved", &[("p", p.display().to_string())]));
                true
            }
            Err(e) => {
                self.log(format!("{} {e}", self.tx.t("log.error")));
                false
            }
        }
    }

    fn sp_restore(&mut self) {
        let Some(p) = rfd::FileDialog::new().set_title(self.tx.t("sp.restore")).add_filter("Text", &["txt", "nc", "gcode"]).pick_file() else { return };
        let text = match std::fs::read(&p) {
            Ok(b) => String::from_utf8_lossy(&b).to_string(),
            Err(e) => {
                self.log(format!("{} {e}", self.tx.t("log.error")));
                return;
            }
        };
        let mut n = 0u32;
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let Some((key, v)) = restore_line(line) else { continue };
            if !self.link.settings.contains_key(&key) {
                continue;
            }
            set_edit(&self.link.settings, &mut self.sp.edits, &key, &v);
            n += 1;
        }
        self.log(self.tx.tv("sp.restoreLoaded", &[("n", n.to_string()), ("changed", self.sp.edits.len().to_string())]));
    }

    fn sp_is_esp32(&self) -> bool {
        let s = self.link.firmware.clone().unwrap_or_default().to_ascii_lowercase();
        ["fluidnc", "esp32", "mks", "dlc32"].iter().any(|w| s.contains(w)) || self.link.target.starts_with("tcp://")
    }

    /// Seite zeichnen
    pub fn settings_page(&mut self, ui: &mut egui::Ui, r: Rect) {
        let tx = Texts::new(&self.tx.lang);
        let connected = self.link.connected();
        // K40, Marlin, Ruida: keine $$-Werte – nur Erklärung, bei Marlin dazu „M503 zeigen“ (model/mount_settings_page der App)
        if let Some((p, text)) = protocol_card(&tx, connected, self.link.protocol(), &self.sp_fw().1) {
            let mut m503 = false;
            ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                egui::ScrollArea::vertical().id_salt("sp-scroll").auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_max_width(r.width() - 16.0);
                    crate::pagelook::card(ui, "", |ui| {
                        let icon = if p == "sp.marlin" { "printer" } else { "flame" };
                        crate::pagelook::h2(ui, &mut self.icons, Some(icon), &plain(&tx.t(&format!("{p}.title"))));
                        ui.add_space(6.0);
                        ui.add(egui::Label::new(RichText::new(plain(&text)).color(TEXT)).wrap());
                        ui.add_space(4.0);
                        for i in 1..=3 {
                            ui.add(egui::Label::new(RichText::new(format!("•  {}", plain(&tx.t(&format!("{p}.li{i}"))))).color(TEXT)).wrap());
                        }
                        if p == "sp.marlin" {
                            ui.add_space(8.0);
                            m503 = crate::pagelook::button(ui, &tx.t("sp.marlin.show"), false, false, true).clicked();
                        }
                    });
                });
            });
            if m503 {
                self.log("> M503".into());
                if let Err(e) = self.link.send("M503") {
                    self.log(e);
                }
            }
            return;
        }
        let busy = self.sp.busy();
        let (fw, ver) = self.sp_fw();
        let have = !self.link.settings.is_empty();
        let n_edits = self.sp.edits.len();
        let mut act: Option<&'static str> = None;
        let mut changes: Vec<(String, Change)> = vec![];
        let mut calc_apply: Option<(String, String)> = None;
        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
            egui::ScrollArea::vertical().id_salt("sp-scroll").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(r.width() - 16.0);
                // .sp-head: links Überschrift + Beschreibung, rechts die Knöpfe (.sp-actions)
                let head_w = ui.available_width();
                ui.horizontal_top(|ui| {
                    let left_w = (head_w - 520.0).max(260.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(left_w);
                        crate::pagelook::h2(ui, &mut self.icons, Some("sliders"), &tx.t("sp.title"));
                        ui.add_space(4.0);
                        crate::pagelook::desc(ui, &tx.t("sp.desc"));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min).with_main_wrap(true), |ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        use crate::pagelook::button as b;
                        // von rechts nach links: WLAN, Werkseinstellung, Laden, Sichern, Verwerfen, Schreiben, Lesen
                        if b(ui, &tx.t("wifi.title"), false, false, connected && !busy).on_hover_text(tx.t("wifi.btnTip")).clicked() {
                            act = Some("wifi");
                        }
                        if b(ui, &tx.t("sp.rst.btn"), false, true, connected && !busy).on_hover_text(tx.t("sp.rst.tip")).clicked() {
                            act = Some("factory");
                        }
                        if b(ui, &format!("↑ {}", tx.t("sp.restore")), false, false, have).on_hover_text(tx.t("sp.restoreTip")).clicked() {
                            act = Some("restore");
                        }
                        if b(ui, &format!("↓ {}", tx.t("sp.backup")), false, false, have).on_hover_text(tx.t("sp.backupTip")).clicked() {
                            act = Some("backup");
                        }
                        if b(ui, &format!("× {}", tx.t("sp.discard")), false, false, n_edits > 0 && !busy).clicked() {
                            act = Some("discard");
                        }
                        if b(ui, &tx.tv("sp.write", &[("n", n_edits.to_string())]), true, false, connected && n_edits > 0 && !busy).on_hover_text(tx.t("sp.writeTip")).clicked() {
                            act = Some("write");
                        }
                        let read = if busy { format!("↻ {}", tx.t("sp.reading")) } else { format!("↻ {}", tx.t("sp.read")) };
                        if b(ui, &read, false, false, connected && !busy).on_hover_text(tx.t("sp.readTip")).clicked() {
                            act = Some("read");
                        }
                    });
                });
                ui.add_space(6.0);
                let fw_ver = format!("{fw} {ver}").trim().to_string();
                let status = if connected {
                    if have {
                        tx.tv("sp.statusData", &[("fw", if fw_ver.is_empty() { "GRBL".into() } else { fw_ver.clone() }), ("n", self.link.settings.len().to_string())])
                    } else {
                        tx.t("sp.statusNoData")
                    }
                } else {
                    tx.t("sp.statusOffline")
                };
                // .sp-status: 0,78 rem gedämpft; .sp-warn: gelber Kasten
                ui.label(RichText::new(plain(&status)).color(MUTED).font(theme::font(10.14, W::Regular)));
                ui.add_space(6.0);
                if fw == "FluidNC" {
                    crate::pagelook::box_note(ui, crate::pagelook::Note::Warn, &tx.t("sp.fluidnc"));
                    ui.add_space(6.0);
                }
                let v = View { settings: &self.link.settings, edits: &self.sp.edits, fw: &fw };
                if v.is_hal() && have {
                    let loaded = self.sp.hal.as_ref().is_some_and(|h| h.loaded());
                    ui.label(RichText::new(tx.t(if loaded { "sp.hal.note" } else { "sp.hal.notLoaded" })).color(if loaded { MUTED } else { WARNING }));
                }
                if connected {
                    crate::sphal::board_card(ui, &tx, &self.link.info, &fw_ver);
                }
                ui.add_space(6.0);
                if !have {
                    crate::pagelook::empty_box(ui, &tx.t(if connected { "sp.emptyConnected" } else { "sp.emptyOffline" }));
                    return;
                }
                // Achsen
                card(ui, &tx.t("sp.group.axes"), |ui| {
                    egui::Grid::new("sp-axes").striped(true).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                        ui.label("");
                        for (b, u) in AXIS_BASE.iter().zip(AXIS_UNITS) {
                            ui.label(RichText::new(format!("{} ({u})", tx.t(&format!("sp.axis.{b}")))).color(MUTED)).on_hover_text(tx.t(&format!("sp.axisHelp.{b}")));
                        }
                        ui.end_row();
                        for (ai, a) in AXES[..v.axis_count()].iter().enumerate() {
                            ui.label(RichText::new(*a).strong());
                            for b in AXIS_BASE {
                                let key = format!("${}", b + ai as u32);
                                if let Some(c) = field(ui, &tx, &v, &mut self.sp.bufs, &key, "float", None, true) {
                                    changes.push((key, c));
                                }
                            }
                            ui.end_row();
                        }
                    });
                    for b in AXIS_BASE {
                        ui.label(RichText::new(format!("{} (${b}…): {}", tx.t(&format!("sp.axis.{b}")), tx.t(&format!("sp.axisHelp.{b}")))).color(DIM).font(theme::font(9.4, W::Regular)));
                    }
                });
                // Schritte/mm-Rechner
                card(ui, &tx.t("sp.calc.title"), |ui| {
                    ui.label(RichText::new(tx.t("sp.calc.desc")).color(MUTED).font(theme::font(9.6, W::Regular)));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tx.t("sp.calc.axis"));
                        egui::ComboBox::from_id_salt("sp-calc-axis").selected_text(self.sp.calc_axis.clone()).width(50.0).show_ui(ui, |ui| {
                            for a in ["X", "Y", "Z"] {
                                ui.selectable_value(&mut self.sp.calc_axis, a.to_string(), a);
                            }
                        });
                        ui.label(tx.t("sp.calc.target"));
                        ui.add(egui::TextEdit::singleline(&mut self.sp.calc_target).desired_width(60.0));
                        ui.label("mm");
                        if ui.add_enabled(connected, egui::Button::new(format!("→ {}", tx.t("sp.calc.move")))).on_hover_text(tx.t("sp.calc.moveTip")).clicked() {
                            act = Some("move");
                        }
                        ui.label(tx.t("sp.calc.measured"));
                        ui.add(egui::TextEdit::singleline(&mut self.sp.calc_measured).desired_width(60.0).hint_text("mm"));
                        ui.label("mm");
                    });
                    let ai = AXES.iter().position(|x| *x == self.sp.calc_axis).map(|i| i as i64).unwrap_or(-1);
                    let key = format!("${}", 100 + ai);
                    // wie in der App: Wert der Achse aus „steps“ (aktueller Wert samt Änderung)
                    let old = parse_float(&v.cur(&key));
                    let res = calc_steps(old, parse_float(&self.sp.calc_target), parse_float(&self.sp.calc_measured));
                    ui.horizontal(|ui| {
                        if let Some(nv) = res {
                            ui.label(RichText::new(tx.tv("sp.calc.result", &[("key", key.clone()), ("old", crate::jsmath::to_fixed(old, 3)), ("v", crate::jsmath::to_fixed(nv, 3))])).color(TEXT));
                        }
                        if ui.add_enabled(res.is_some(), egui::Button::new(format!("✓ {}", tx.t("sp.calc.apply")))).clicked() {
                            if let Some(nv) = res.filter(|x| *x > 0.0) {
                                calc_apply = Some((key.clone(), crate::jsmath::js_num(nv)));
                            }
                        }
                    });
                });
                let v = View { settings: &self.link.settings, edits: &self.sp.edits, fw: &fw };
                for g in v.groups() {
                    card(ui, &tx.t(&format!("sp.group.{g}")), |ui| {
                        for d in DEFS.iter().filter(|d| d.group == g) {
                            let key = format!("${}", d.n);
                            if let Some(c) = row(ui, &tx, &v, &mut self.sp.bufs, &key, d) {
                                changes.push((key, c));
                            }
                        }
                    });
                }
                let others = v.others();
                if let Some(h) = self.sp.hal.as_ref().filter(|h| v.is_hal() && h.loaded()) {
                    changes.extend(crate::sphal::hal_sections(ui, &tx, &v, &mut self.sp.bufs, h, &others));
                } else if !others.is_empty() {
                    let title = format!("{} ({})", tx.t("sp.group.other"), others.len());
                    card(ui, &title, |ui| {
                        ui.label(RichText::new(tx.tv("sp.otherDesc", &[("fw", if fw.is_empty() { "?".into() } else { fw.clone() })])).color(MUTED).font(theme::font(9.6, W::Regular)));
                        ui.horizontal_wrapped(|ui| {
                            for k in &others {
                                let col = if v.edited(k) { ACCENT } else { MUTED };
                                ui.label(RichText::new(k).color(col).monospace());
                                if let Some(c) = field(ui, &tx, &v, &mut self.sp.bufs, k, v.other_kind(k), None, false) {
                                    changes.push((k.clone(), c));
                                }
                                ui.add_space(8.0);
                            }
                        });
                    });
                }
            });
        });
        for (k, c) in changes {
            self.sp_change(&k, c);
        }
        if let Some((key, v)) = calc_apply {
            set_edit(&self.link.settings, &mut self.sp.edits, &key, &v);
            self.log(self.tx.tv("sp.calc.applied", &[("key", key), ("v", v)]));
        }
        match act {
            Some("read") => self.sp_read(),
            Some("write") => {
                if !self.sp_free() {
                    self.log(self.tx.t("m.why.job running"));
                } else {
                    self.sp.ask = Some(Ask::Write);
                }
            }
            Some("discard") => {
                self.sp.edits.clear();
                self.sp.bufs.clear();
            }
            Some("backup") => {
                self.sp_backup();
            }
            Some("restore") => self.sp_restore(),
            Some("wifi") => self.wifi_open(),
            Some("factory") => {
                if !self.sp_free() {
                    self.log(self.tx.t("m.why.job running"));
                } else {
                    self.sp.ask = Some(Ask::Reset("$", have));
                }
            }
            Some("move") => {
                if !self.sp_free() {
                    self.log(self.tx.t("conn.connectFirst"));
                } else {
                    let d = parse_float(&self.sp.calc_target);
                    if d > 0.0 {
                        self.sp.ask = Some(Ask::Move(self.sp.calc_axis.clone(), d));
                    }
                }
            }
            _ => {}
        }
        self.sp_dialogs(ui.ctx());
    }

    /// Rückfragen und das Fenster „Werkseinstellung“
    fn sp_dialogs(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.sp.ask.clone() else { return };
        let tx = Texts::new(&self.tx.lang);
        let mut answer: Option<bool> = None;
        let mut next = ask.clone();
        egui::Modal::new(egui::Id::unique("sp-ask")).show(ctx, |ui| {
            ui.set_max_width(460.0);
            match &ask {
                Ask::Write => {
                    ui.label(tx.tv("sp.confirmWrite", &[("n", self.sp.edits.len().to_string())]));
                }
                Ask::Move(a, d) => {
                    ui.label(tx.tv("sp.calc.confirmMove", &[("a", a.clone()), ("d", crate::jsmath::js_num(*d))]));
                }
                Ask::ResetSure(k, _) => {
                    let o = match *k { "$" => "1", "#" => "2", _ => "3" };
                    ui.label(tx.tv("sp.rst.confirm", &[("what", tx.t(&format!("sp.rst.o{o}")))]));
                }
                Ask::Reset(k, b) => {
                    let (mut k, mut b) = (*k, *b);
                    let esp = self.sp_is_esp32();
                    let have = !self.link.settings.is_empty();
                    ui.label(RichText::new(tx.t("sp.rst.title")).font(theme::font(12.0, W::Bold)).color(TEXT));
                    ui.label(RichText::new(tx.t("sp.rst.intro")).color(MUTED));
                    for (kk, n) in [("$", "1"), ("#", "2"), ("*", "3")] {
                        let wifi = if kk == "*" && esp { format!(" {}", tx.t("sp.rst.wifi")) } else { String::new() };
                        ui.radio_value(&mut k, kk, format!("{} $RST={kk}", tx.t(&format!("sp.rst.o{n}"))));
                        ui.label(RichText::new(format!("{}{wifi}", tx.t(&format!("sp.rst.d{n}")))).color(DIM).font(theme::font(9.4, W::Regular)));
                    }
                    if self.sp_fw().0 == "FluidNC" {
                        ui.label(RichText::new(tx.t("sp.rst.fluid")).color(WARNING));
                    }
                    if k == "*" && esp && self.link.target.starts_with("tcp://") {
                        ui.label(RichText::new(tx.t("sp.rst.viaWifi")).color(WARNING));
                    }
                    ui.add_enabled(have, egui::Checkbox::new(&mut b, tx.t("sp.rst.backup")));
                    ui.label(RichText::new(tx.t("sp.rst.after")).color(MUTED));
                    next = Ask::Reset(k, b);
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                // Abbrechen zuerst: Enter startet nie etwas
                let cancel = if matches!(ask, Ask::Reset(..)) { tx.t("sp.rst.cancel") } else { tx.t("dlg.cancel") };
                if ui.button(RichText::new(cancel).strong()).clicked() {
                    answer = Some(false);
                }
                let ok = match ask {
                    Ask::Reset(..) => tx.t("sp.rst.go"),
                    _ => tx.t("nat.yes"),
                };
                if ui.button(RichText::new(ok).color(if matches!(ask, Ask::Write | Ask::Move(..)) { TEXT } else { DANGER })).clicked() {
                    answer = Some(true);
                }
            });
        });
        match answer {
            None => self.sp.ask = Some(next),
            Some(false) => self.sp.ask = None,
            Some(true) => {
                self.sp.ask = None;
                match next {
                    Ask::Write => {
                        let edits = self.sp.edits.clone();
                        self.sp_spawn(move |io, _, _| run_write(io, &edits));
                    }
                    Ask::Move(a, d) => {
                        let line = calc_move_line(&a, d);
                        self.sp_spawn(move |io, _, _| {
                            let r = io.send_and_wait(&line, WRITE_MS, false);
                            if !r.ok && r.code > 0 {
                                io.log(format!("{} {}", io.tx.t("log.error"), err_of(&io.tx, r.code)));
                            }
                            Done::Move
                        });
                    }
                    Ask::Reset(k, b) => self.sp.ask = Some(Ask::ResetSure(k, b)),
                    Ask::ResetSure(k, b) => {
                        // ohne gespeicherte Sicherung kein Zurücksetzen (Abbrechen im Speichern-Dialog = abbrechen)
                        if b && k != "#" && !self.link.settings.is_empty() && !self.sp_backup() {
                            self.log(self.tx.t("sp.rst.noBackup"));
                            return;
                        }
                        self.sp_spawn(move |io, c, cd| run_reset(io, k, c, cd));
                    }
                }
            }
        }
    }
}

/// Kasten wie .sp-card der App (pagelook.rs): bg-input, Rand, Rundung 8
pub(crate) fn card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    crate::pagelook::card(ui, title, body);
}

/// eine Einstellung: Kennung, Name, Erklärung, Feld, Einheit
fn row(ui: &mut egui::Ui, tx: &Texts, v: &View, bufs: &mut HashMap<String, String>, key: &str, d: &Def) -> Option<Change> {
    // .sp-row: Kennung (Mono, Akzent) | Name halbfett + Erklärung gedämpft | Feld rechts mit Einheit; Linie darüber;
    // geändert: gelblich hinterlegt (.sp-row-changed)
    let mut out = None;
    let top = ui.cursor().min.y;
    let full = ui.available_width();
    let line = ui.painter().add(egui::Shape::Noop);
    let resp = ui.horizontal_top(|ui| {
        ui.add_space(4.0);
        ui.add_sized(vec2(46.0, 18.0), egui::Label::new(RichText::new(key).font(theme::mono(9.6)).color(ACCENT)));
        ui.vertical(|ui| {
            ui.set_width((full - 46.0 - 190.0 - 30.0).max(140.0));
            ui.add(egui::Label::new(RichText::new(tx.t(&format!("set.{}.n", d.n))).font(theme::font(10.9, W::Semi)).color(TEXT)).wrap());
            ui.add(egui::Label::new(RichText::new(tx.t(&format!("set.{}.d", d.n))).color(MUTED).font(theme::font(9.6, W::Regular))).wrap());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_sized(vec2(44.0, 18.0), egui::Label::new(RichText::new(d.unit.unwrap_or("")).color(MUTED).font(theme::font(9.1, W::Regular))));
            out = field(ui, tx, v, bufs, key, d.kind, Some(d), false);
        });
    });
    let r = Rect::from_min_max(pos2(resp.response.rect.min.x, top - 4.0), pos2(resp.response.rect.min.x + full, resp.response.rect.max.y + 4.0));
    let shape = if v.edited(key) {
        egui::Shape::rect_filled(r, 6, Color32::from_rgba_unmultiplied(255, 176, 32, 18))
    } else {
        egui::Shape::line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, crate::theme::BORDER))
    };
    ui.painter().set(line, shape);
    ui.add_space(9.0);
    out
}

/// Eingabefeld (field_model + settingsw.rs field); meldet eine Änderung erst beim Verlassen des Feldes
#[allow(clippy::too_many_arguments)]
pub(crate) fn field(ui: &mut egui::Ui, tx: &Texts, v: &View, bufs: &mut HashMap<String, String>, key: &str, kind: &str, def: Option<&Def>, narrow: bool) -> Option<Change> {
    let cur = v.cur(key);
    if !v.settings.contains_key(key) && !v.edited(key) {
        ui.label(RichText::new("–").color(DIM));
        return None;
    }
    let changed = v.edited(key);
    let mut text_field = |ui: &mut egui::Ui, kind: &str, secret: bool, width: f32| -> Option<Change> {
        let mut s = bufs.get(key).cloned().unwrap_or_else(|| cur.clone());
        // .sp-input: Mono, rechtsbündig
        let mut te = egui::TextEdit::singleline(&mut s).password(secret).desired_width(width).font(theme::mono(10.14)).align(egui::Align2::RIGHT_CENTER).id(egui::Id::unique(("sp-f", key)));
        if changed {
            te = te.text_color(ACCENT);
        }
        let r = ui.add(te);
        if r.changed() {
            bufs.insert(key.to_string(), s.clone());
        }
        if r.lost_focus() {
            let b = bufs.remove(key);
            if let Some(b) = b {
                return Some(Change(kind.to_string(), b, false, 0));
            }
        }
        None
    };
    match kind {
        "bool" => {
            let on = cur.trim() == "1";
            let mut c = on;
            let label = tx.t(if on { "set.on" } else { "set.off" });
            if ui.checkbox(&mut c, label).changed() {
                return Some(Change("bool".into(), String::new(), c, 0));
            }
            None
        }
        "mask" => {
            let m = bits_of(&cur);
            let mut out = None;
            for (i, a) in AXES[..v.axis_count().max(3)].iter().enumerate() {
                let mut c = m & (1 << i) != 0;
                if ui.checkbox(&mut c, *a).changed() {
                    out = Some(Change("mask".into(), String::new(), c, i as u32));
                }
            }
            if let Some(c) = text_field(ui, "int", false, 44.0) {
                out = Some(c);
            }
            out
        }
        "enum" if def.is_some_and(|d| !d.opts.is_empty()) => {
            let d = def.unwrap();
            let n = parse_int(&cur);
            let label = |o: u32| format!("{o} – {}", tx.t(&format!("set.{}.o{o}", d.n)));
            let shown = d.opts.iter().find(|o| **o as f64 == n).map(|o| label(*o)).unwrap_or_else(|| cur.clone());
            let mut pick: Option<String> = None;
            egui::ComboBox::from_id_salt(("sp-enum", key)).selected_text(shown).width(200.0).show_ui(ui, |ui| {
                for o in d.opts {
                    if ui.selectable_label(*o as f64 == n, label(*o)).clicked() {
                        pick = Some(o.to_string());
                    }
                }
            });
            pick.map(|p| Change("enum".into(), p, false, 0))
        }
        "text" => text_field(ui, "text", v.is_secret(key), 200.0),
        "password" => text_field(ui, "text", true, 200.0),
        k => text_field(ui, k, false, if narrow { 80.0 } else { 100.0 }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use std::sync::Mutex;

    fn en() -> Texts {
        Texts::new("en")
    }
    fn map(kv: &[(&str, &str)]) -> HashMap<String, String> {
        kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn protocol_cards_like_the_app() {
        let tx = en();
        assert_eq!(protocol_card(&tx, false, "marlin", "2.1"), None);
        assert_eq!(protocol_card(&tx, true, "grbl", "1.1h"), None);
        let (p, t) = protocol_card(&tx, true, "marlin", "2.1.2").unwrap();
        assert_eq!((p, t.as_str()), ("sp.marlin", tx.tv("sp.marlin.text", &[("v", "2.1.2".into())]).as_str()));
        assert!(t.contains("Marlin 2.1.2 has no $$ values"), "{t}");
        assert!(protocol_card(&tx, true, "k40", "").unwrap().1.contains("(M2)"));
        assert!(protocol_card(&tx, true, "ruida", "").unwrap().1.contains("(card ?)"));
        // in allen Sprachen: Titel, Text und drei Punkte
        for (l, _) in crate::texts::LANGS {
            let t = Texts::new(l);
            for p in ["sp.k40", "sp.marlin", "sp.ruida"] {
                for k in ["title", "text", "li1", "li2", "li3"] {
                    assert!(t.has_key(&format!("{p}.{k}")), "{l}: {p}.{k}");
                }
            }
        }
    }

    #[test]
    fn field_changes_like_the_app() {
        assert_eq!(field_value("bool", "", true, 0, "0").as_deref(), Some("1"));
        assert_eq!(field_value("mask", "", true, 2, "3").as_deref(), Some("7"));
        assert_eq!(field_value("mask", "", false, 0, "7").as_deref(), Some("6"));
        assert_eq!(field_value("mask", "", true, 1, "abc").as_deref(), Some("2"));
        assert_eq!(field_value("float", " 80,5 ", false, 0, "").as_deref(), Some("80.5"));
        assert_eq!(field_value("float", "abc", false, 0, ""), None);
        assert_eq!(field_value("float", "  ", false, 0, ""), None);
        assert_eq!(field_value("int", "12x", false, 0, "").as_deref(), Some("12x"));
        assert_eq!(field_value("text", "  Heim ", false, 0, "").as_deref(), Some("Heim"));
        assert_eq!(field_value("text", "   ", false, 0, ""), None);
        assert_eq!(field_value("enum", "2", false, 0, "").as_deref(), Some("2"));
    }

    #[test]
    fn same_value_is_no_change() {
        let s = map(&[("$100", "80.000"), ("$51", "MKS")]);
        let mut e = BTreeMap::new();
        set_edit(&s, &mut e, "$100", "80");
        assert!(e.is_empty());
        set_edit(&s, &mut e, "$100", "80.5");
        assert_eq!(e.get("$100").map(String::as_str), Some("80.5"));
        set_edit(&s, &mut e, "$100", "80.0000");
        assert!(e.is_empty());
        set_edit(&s, &mut e, "$51", " MKS ");
        assert!(e.is_empty());
        assert_eq!(normalize("1e3"), "1000");
        assert_eq!(normalize("0.010"), "0.01");
    }

    #[test]
    fn restore_and_backup_lines() {
        assert_eq!(restore_line("  $100 = 80.5 ; x"), Some(("$100".into(), "80.5".into())));
        assert_eq!(restore_line("$32=1"), Some(("$32".into(), "1".into())));
        assert_eq!(restore_line("$53=Heimnetz"), None);
        assert_eq!(restore_line("; CNC Craft"), None);
        assert_eq!(restore_line("$=1"), None);
        assert_eq!(restore_line("$12=-0.5"), Some(("$12".into(), "-0.5".into())));
        let s = map(&[("$130", "300.000"), ("$2", "0"), ("$100", "80")]);
        assert_eq!(backup_text(&s, "Grbl", "1.1h", "2026-12-13T10:00:00.000Z"), "; CNC Craft – Grbl 1.1h – 2026-12-13T10:00:00.000Z\n$2=0\n$100=80\n$130=300.000\n");
        assert_eq!(sort_keys(vec!["$130".into(), "$2".into(), "$100".into(), "$20".into()]), vec!["$2", "$20", "$100", "$130"]);
    }

    #[test]
    fn calculator_like_the_app() {
        assert_eq!(calc_steps(80.0, 100.0, 98.0), Some(81.633));
        assert_eq!(calc_steps(80.0, 100.0, 0.0), None);
        assert_eq!(calc_steps(f64::NAN, 100.0, 99.0), None);
        assert_eq!(calc_move_line("X", 100.0), "$J=G21 G91 X100 F500");
        assert_eq!(calc_move_line("Z", 12.5), "$J=G21 G91 Z12.5 F500");
    }

    #[test]
    fn groups_secrets_and_others() {
        let s = map(&[("$52", "x"), ("$100", "80"), ("$75", "geheim"), ("$300", "name"), ("$103", "10"), ("$32", "0")]);
        let e = BTreeMap::new();
        let mks = View { settings: &s, edits: &e, fw: "Grbl" };
        assert!(mks.groups().contains(&"mks"));
        assert!(mks.is_secret("$52") && !mks.is_secret("$75"));
        assert_eq!(mks.axis_count(), 4);
        assert_eq!(mks.others(), vec!["$75", "$300"]);
        assert_eq!(mks.other_kind("$300"), "text");
        let hal = View { settings: &s, edits: &e, fw: "grblHAL" };
        assert!(!hal.groups().contains(&"mks"));
        assert!(hal.is_secret("$75") && !hal.is_secret("$52"));
        // bei grblHAL bedeuten $40–$54 etwas anderes: unter „Weitere“
        assert_eq!(hal.others(), vec!["$52", "$75", "$300"]);
        assert_eq!(hal.other_kind("$75"), "password");
        assert_eq!(wizard_lines("laser", "1000"), vec![("$32", "1".to_string()), ("$30", "1000".to_string())]);
        assert_eq!(wizard_lines("mill", "1000"), vec![("$32", "0".to_string())]);
        assert_eq!(fw_parts(Some("grblHAL 1.1f")), ("grblHAL".into(), "1.1f".into()));
    }

    fn board() -> (Link, Board) {
        let (b, r, w) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(r, w);
        let t0 = Instant::now();
        while link.welcomes == 0 && t0.elapsed().as_secs() < 3 {
            link.poll(&en());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (link, b)
    }
    fn io(link: &Link, log: Arc<Mutex<Vec<String>>>) -> Pio {
        Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(move |s| log.lock().unwrap().push(s)))
    }

    /// Schreiben gegen das Schein-Board: genau die Zeilen der App, nach Nummer sortiert, dann $$ zum Zurücklesen
    #[test]
    fn write_sends_exactly_the_app_lines() {
        let (mut link, b) = board();
        let log = Arc::new(Mutex::new(vec![]));
        let p = io(&link, log.clone());
        assert_eq!(run_read(&p), Done::Read { ok: true });
        let mut e = BTreeMap::new();
        e.insert("$130".to_string(), "310".to_string());
        e.insert("$32".to_string(), "1".to_string());
        e.insert("$27".to_string(), "2.5".to_string());
        let d = run_write(&p, &e);
        assert_eq!(d, Done::Write { ok: 3, failed: 0, clear: vec!["$27".into(), "$32".into(), "$130".into()] });
        let lines = b.lines();
        assert_eq!(lines, vec!["$$", "$27=2.5", "$32=1", "$130=310", "$$"]);
        link.poll(&en());
        assert_eq!(link.settings.get("$32").map(String::as_str), Some("1"));
        assert_eq!(link.settings.get("$130").map(String::as_str), Some("310"));
        assert!(log.lock().unwrap().iter().any(|l| l == "[$$] 3 written, 0 failed."), "{:?}", log.lock().unwrap());
    }

    #[test]
    fn rejected_value_is_reported_and_kept() {
        let (link, b) = board();
        let log = Arc::new(Mutex::new(vec![]));
        let p = io(&link, log.clone());
        let mut e = BTreeMap::new();
        e.insert("$999".to_string(), "1".to_string());
        e.insert("$22".to_string(), "0".to_string());
        let d = run_write(&p, &e);
        assert_eq!(d, Done::Write { ok: 1, failed: 1, clear: vec!["$22".into()] });
        assert_eq!(b.lines(), vec!["$22=0", "$999=1", "$$"]);
        let l = log.lock().unwrap();
        assert!(l.iter().any(|x| x.starts_with("[$$] $999=1 rejected:")), "{l:?}");
    }

    /// ein Stopp mitten in der Reihe: danach geht nichts mehr hinaus (auch kein $$)
    #[test]
    fn a_stop_ends_the_write() {
        let (link, b) = board();
        let p = io(&link, Arc::new(Mutex::new(vec![])));
        link.stop().unwrap();
        let mut e = BTreeMap::new();
        e.insert("$22".to_string(), "0".to_string());
        let d = run_write(&p, &e);
        assert_eq!(d, Done::Write { ok: 0, failed: 0, clear: vec![] });
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(b.lines().iter().all(|l| !l.starts_with('$')), "{:?}", b.lines());
    }

    #[test]
    fn factory_reset_and_wizard_write() {
        let (link, b) = board();
        let p = io(&link, Arc::new(Mutex::new(vec![])));
        let (c, cd) = (AtomicBool::new(false), AtomicBool::new(true));
        assert_eq!(run_reset(&p, "#", &c, &cd), Done::Reset { kind: "#".into(), ok: true });
        assert!(!c.load(Ordering::SeqCst));
        assert_eq!(run_reset(&p, "$", &c, &cd), Done::Reset { kind: "$".into(), ok: true });
        assert!(c.load(Ordering::SeqCst));
        assert_eq!(b.lines(), vec!["$RST=#", "$RST=$", "$$"]);
        assert_eq!(run_wizard(&p, "laser", "1000", "Grbl"), Done::Wizard { wrote: vec![("$32".into(), "1".into())] });
        // $30 kennt das Schein-Board nicht (error:3): wird gemeldet, nicht übernommen
        assert_eq!(b.lines()[3..], ["$32=1", "$30=1000"]);
        assert_eq!(run_wizard(&p, "mill", "1000", "FluidNC"), Done::Wizard { wrote: vec![] });
        assert_eq!(b.lines().len(), 5, "FluidNC: nichts geschickt");
    }

    #[test]
    fn texts_exist_in_every_language() {
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            let mut keys: Vec<String> = [
                "sp.title", "sp.desc", "sp.read", "sp.reading", "sp.readTip", "sp.write", "sp.writeTip", "sp.discard", "sp.backup", "sp.backupTip", "sp.restore",
                "sp.restoreTip", "sp.rst.btn", "sp.rst.tip", "sp.statusData", "sp.statusNoData", "sp.statusOffline", "sp.fluidnc", "sp.emptyConnected",
                "sp.emptyOffline", "sp.group.axes", "sp.calc.title", "sp.calc.desc", "sp.calc.axis", "sp.calc.target", "sp.calc.move", "sp.calc.moveTip",
                "sp.calc.measured", "sp.calc.result", "sp.calc.apply", "sp.calc.applied", "sp.calc.confirmMove", "sp.group.other", "sp.otherDesc", "sp.confirmWrite",
                "sp.rst.confirm", "sp.rst.title", "sp.rst.intro", "sp.rst.wifi", "sp.rst.fluid", "sp.rst.viaWifi", "sp.rst.backup", "sp.rst.after", "sp.rst.cancel",
                "sp.rst.go", "sp.rst.noBackup", "sp.rst.running", "sp.rst.failed", "sp.rst.done", "sp.rst.doneOffsets", "sp.readOk", "sp.readFailed", "sp.written",
                "sp.writeFailed", "sp.noAnswer", "sp.backupSaved", "sp.restoreLoaded", "set.on", "set.off", "m.why.job running", "mw.fluidnc", "mw.wrote",
                "mw.writeFail", "nat.sp.halNo", "nat.yes", "dlg.cancel",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            for b in AXIS_BASE {
                keys.push(format!("sp.axis.{b}"));
                keys.push(format!("sp.axisHelp.{b}"));
            }
            for g in GROUPS {
                keys.push(format!("sp.group.{g}"));
            }
            for n in 1..=3 {
                keys.push(format!("sp.rst.o{n}"));
                keys.push(format!("sp.rst.d{n}"));
            }
            for d in DEFS {
                keys.push(format!("set.{}.n", d.n));
                keys.push(format!("set.{}.d", d.n));
                for o in d.opts {
                    keys.push(format!("set.{}.o{o}", d.n));
                }
            }
            for k in keys {
                assert!(tx.has(&k), "{l}: {k}");
            }
        }
    }
}
