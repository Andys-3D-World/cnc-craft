//! WERKZEUGWECHSEL WÄHREND EINES JOBS – die Abläufe von src-ui/tcflow.rs der App (gleiche Zeilen, gleiche
//! Reihenfolge, gleiche Meldungen), hier in einem eigenen Faden mit der Antast-Routine aus probeio.rs.
//!
//! Der Job hält am M6 (oder M0 mit Werkzeugwechsel-Kommentar) selbst an (machine.rs: „machine-job-toolchange“). Dann:
//! Spindel aus, Z NUR NACH OBEN, zur Wechselposition, den Nutzer fragen, wahlweise mit festem Sensor oder Tastplatte
//! neu messen (G10 L20 P0 Z…), zurück (erst hoch, dann X/Y, dann höchstens bis zur alten Höhe), Spindel wieder an
//! wie vorher, Job weiter. Nachmessen bei langen Jobs (Wärmegang) nutzt denselben Ablauf.
//!
//! SICHERHEIT: Jede Zeile geht über `Pio::step` – nach einem Stopp, Reset, Trennen (Stopp-Zähler) oder einem Auslösen
//! des Wächters geht nichts mehr hinaus, und ein abgebrochener Ablauf bleibt abgebrochen (`cancelled`). Weiter geht
//! der Job nur nach einem Klick des Nutzers (oder beim festen Sensor nach erfolgreichem Messen, wie in der App).
//! Nicht an einer echten Maschine ausprobiert – nur gegen das Schein-GRBL (fakegrbl.rs).
use crate::jsmath::{js_num, to_fixed};
use crate::probeio::{Pio, ProbeSet};
use crate::spindlestart::Setting;
use crate::texts::Texts;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// Größere Abweichung beim Nachmessen wird nicht ohne Nachfrage übernommen (mm)
pub const DRIFT_MAX: f64 = 0.3;

/// Lage vor dem Wechsel: Maschinen-X/Y, Werkstück-Z und Programm-Zustand ($G ohne Klammern)
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub x: f64,
    pub y: f64,
    pub wz: f64,
    pub gc: String,
}

/// Das neue Werkzeug (toolInfo der App)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tool {
    pub num: Option<u32>,
    pub name: String,
    pub d: Option<f64>,
}

/// Zustand des Ablaufs und des Dialogs (tc und ts in toolChange.ts)
#[derive(Debug)]
pub struct Tc {
    /// "change" oder "drift"
    pub kind: String,
    /// idle, manual, parking, measureRef, travel, waitSwap, waitPlate, probing, failed, waitRemove, returning,
    /// waitResume, aborted
    pub state: String,
    pub msg: String,
    pub tool: Tool,
    pub note: String,
    pub delta: Option<f64>,
    pub z_set: Option<f64>,
    /// Spindel vorher ("M3 S12000", "" = war aus)
    pub spindle: String,
    /// Kontakt des Werkzeugs im Spindel am Sensor (Maschinen-Z)
    pub ref_z: Option<f64>,
    pub drift_ref: Option<f64>,
    pub drift_at: Option<Instant>,
    pub ref_busy: bool,
    pub cancelled: bool,
    /// der Ablauf wartet auf einen Klick
    pub pending: bool,
    pub(crate) answer: Option<String>,
    pub manual_start: Option<Start>,
    pub no_top_logged: bool,
    /// ein Faden läuft
    pub running: bool,
    /// Abbruch-Wunsch des Fadens (Grund, Job beenden) – das Fenster führt ihn aus (tcAbort)
    pub abort_req: Option<(String, bool)>,
    /// Magazin: der nächste Schritt in Worten (stepText)
    pub step_text: String,
}

impl Default for Tc {
    fn default() -> Self {
        Tc {
            kind: "change".into(),
            state: "idle".into(),
            msg: String::new(),
            tool: Tool::default(),
            note: String::new(),
            delta: None,
            z_set: None,
            spindle: String::new(),
            ref_z: None,
            drift_ref: None,
            drift_at: None,
            ref_busy: false,
            cancelled: false,
            pending: false,
            answer: None,
            manual_start: None,
            no_top_logged: false,
            running: false,
            abort_req: None,
            step_text: String::new(),
        }
    }
}

impl Tc {
    /// toolChangeBusy: misst gerade oder steht in einem Schritt außer Ruhe, „von Hand“ und „abgebrochen“
    pub fn busy(&self) -> bool {
        self.ref_busy || !matches!(self.state.as_str(), "idle" | "manual" | "aborted")
    }
}

/// zwischen Fenster und Faden geteilt
#[derive(Default)]
pub struct Shared {
    m: Mutex<Tc>,
    cv: Condvar,
}

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Tc> {
        self.m.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Klick im Dialog (tcAnswer): nur wenn der Ablauf wartet
    pub fn answer(&self, a: &str) {
        let mut g = self.lock();
        if g.pending {
            g.answer = Some(a.to_string());
            drop(g);
            self.cv.notify_all();
        }
    }
    /// Abbrechen (Teil von tcAbort, ohne Senden): abgebrochen, wartender Klick = „cancel“, Zustand „aborted“.
    /// false = nichts zu tun (Ruhe oder schon abgebrochen)
    pub fn abort(&self, reason: &str) -> bool {
        let mut g = self.lock();
        if (g.state == "idle" && !g.ref_busy) || g.state == "aborted" {
            return false;
        }
        g.cancelled = true;
        g.manual_start = None;
        if g.pending {
            g.answer = Some("cancel".into());
        }
        g.ref_busy = false;
        g.state = "aborted".into();
        g.msg = reason.to_string();
        drop(g);
        self.cv.notify_all();
        true
    }
    pub fn set_state(&self, st: &str, msg: &str) {
        let mut g = self.lock();
        g.state = st.to_string();
        g.msg = msg.to_string();
    }
}

/// Abbruch (still) oder Fehler (mit Grund)
#[derive(Debug)]
pub enum E {
    Cancel,
    Fail(String),
}
pub type R<T> = Result<T, E>;

/// Ein Ablauf im eigenen Faden
pub struct Flow {
    pub io: Pio,
    pub sh: Arc<Shared>,
    /// Antast-Einstellungen (cnc_craft_probe)
    pub s: ProbeSet,
    /// Umrichter über M8 (Fräse; spindlestart.rs)
    pub spin: Setting,
    /// Fenster neu zeichnen
    pub wake: Box<dyn Fn() + Send>,
    /// Werkzeugmagazin (Reihe) – nur wenn der Ablauf es braucht (tcmag.rs)
    pub mag: Option<Arc<crate::tcmag::MagIo>>,
}

/// Wort im Programm-Zustand ($G), wie /\bM8\b/
pub fn has_word(gc: &str, w: &str) -> bool {
    gc.split_whitespace().any(|t| t == w)
}

/// „M3 S12000“ aus dem Programm-Zustand ("" = Spindel war aus) – spindle_of in tcflow.rs
pub fn spindle_of(gc: &str) -> String {
    let Some(sp) = gc.split_whitespace().find(|t| *t == "M3" || *t == "M4") else { return String::new() };
    let s = gc
        .split_whitespace()
        .filter_map(|t| t.strip_prefix('S'))
        .map(|r| r.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>())
        .find(|r| !r.is_empty())
        .unwrap_or_else(|| "0".into());
    format!("{sp} S{s}")
}

/// `x | 0`
fn i32_of(x: f64) -> i32 {
    if x.is_finite() {
        (x.trunc() as i64) as i32
    } else {
        0
    }
}

pub(crate) fn f3(v: f64) -> String {
    to_fixed(v, 3)
}

/// Werkzeugwechsel-Muster aller eingebauten Sprachen in ASCII (allBuiltinTexts("gc.toolChange").map(ascii))
fn tool_tpls() -> &'static Vec<String> {
    static T: OnceLock<Vec<String>> = OnceLock::new();
    T.get_or_init(|| crate::texts::LANGS.iter().map(|(l, _)| crate::jobtext::ascii(&Texts::new(l).t("gc.toolChange"))).collect())
}
fn drift_notes() -> &'static Vec<String> {
    static T: OnceLock<Vec<String>> = OnceLock::new();
    T.get_or_init(|| crate::texts::LANGS.iter().map(|(l, _)| crate::jobtext::ascii(&Texts::new(l).t("gc.remeasure"))).collect())
}

/// parseToolNote: Name und Durchmesser aus „WERKZEUGWECHSEL {i}: {name}, Durchmesser {d} mm …“ (jede Sprache)
pub fn parse_tool_note(note: &str) -> Option<(String, Option<f64>)> {
    let t: Vec<&str> = tool_tpls().iter().map(String::as_str).collect();
    crate::toolnote::parse_note(note, &t)
}
/// isDriftNote: Mess-Punkt „Werkzeug nachmessen“ aus cam.ts (in irgendeiner Sprache)?
pub fn is_drift_note(note: &str) -> bool {
    drift_notes().iter().any(|n| n == note)
}

/// toolInfo: Nummer → Werkzeug der Liste (Name, Durchmesser), sonst aus dem Kommentar
pub fn tool_info(note: &str, num: Option<u32>, tools: &[serde_json::Value]) -> Tool {
    if let Some(n) = num.filter(|n| *n > 0) {
        if let Some(tl) = tools.get(n as usize - 1) {
            return Tool { num: Some(n), name: tl["name"].as_str().unwrap_or("").to_string(), d: tl["diameter"].as_f64() };
        }
    }
    let p = parse_tool_note(note);
    let name = p.as_ref().map(|p| p.0.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| note.to_string());
    Tool { num, name, d: p.and_then(|p| p.1) }
}

/// toolLabel (ohne Magazin-Platz: das Probestück fährt kein Magazin): „T2 · 6 mm Fräser · Ø 6 mm“
pub fn tool_label(t: &Tool) -> String {
    let mut s = String::new();
    if let Some(n) = t.num.filter(|n| *n > 0) {
        s += &format!("T{n} · ");
    }
    s += if t.name.is_empty() { "?" } else { &t.name };
    if let Some(d) = t.d {
        s += &format!(" · Ø {} mm", crate::units::fmt_len_short(d, 3.0, false));
    }
    s
}

impl Flow {
    pub(crate) fn t(&self, k: &str) -> String {
        self.io.tx.t(k)
    }
    pub(crate) fn tv(&self, k: &str, v: &[(&str, String)]) -> String {
        self.io.tx.tv(k, v)
    }
    pub(crate) fn log(&self, s: String) {
        self.io.log(s);
    }
    fn sn(&self, k: &str) -> f64 {
        self.s.get(k)
    }
    pub(crate) fn set_state(&self, st: &str, msg: &str) {
        self.sh.set_state(st, msg);
        (self.wake)();
    }
    fn cancelled(&self) -> bool {
        self.sh.lock().cancelled
    }
    fn tripped(&self) -> bool {
        !self.io.w.guard().tripped.is_empty()
    }
    /// abgebrochen, gestoppt (Stopp-Zähler) oder Wächter ausgelöst → nichts mehr senden
    pub(crate) fn bail(&self) -> R<()> {
        if self.cancelled() || self.tripped() || self.io.stopped() {
            Err(E::Cancel)
        } else {
            Ok(())
        }
    }
    pub(crate) fn must(&self, ok: bool, why: &str) -> R<()> {
        self.bail()?;
        if ok {
            Ok(())
        } else {
            Err(E::Fail(why.to_string()))
        }
    }
    pub(crate) fn mpos(&self, i: usize) -> f64 {
        self.io.snap().mpos[i]
    }
    pub(crate) fn wpos(&self, i: usize) -> f64 {
        self.io.snap().wpos[i]
    }
    fn contact(&self) -> bool {
        self.io.snap().pins.contains('P')
    }
    pub(crate) fn step(&self, line: &str) -> bool {
        self.io.step(line, 10000.0)
    }
    pub(crate) fn settled(&self) -> bool {
        self.io.settled(60000.0)
    }
    /// `Math.max(100, Math.min(10000, s.tcFeed || 1500))`
    fn feed(&self) -> f64 {
        let f = self.sn("tcFeed");
        let f = if f == 0.0 || f.is_nan() { 1500.0 } else { f };
        f.min(10000.0).max(100.0)
    }

    /// Auf einen Klick im Dialog warten; abgebrochen oder gestoppt = "cancel"
    pub fn wait_user(&self, st: &str, msg: &str) -> String {
        let mut g = self.sh.lock();
        g.state = st.to_string();
        g.msg = msg.to_string();
        g.answer = None;
        g.pending = true;
        (self.wake)();
        loop {
            if let Some(a) = g.answer.take() {
                g.pending = false;
                return a;
            }
            if g.cancelled || self.io.stopped() {
                g.pending = false;
                return "cancel".into();
            }
            g = self.sh.cv.wait_timeout(g, Duration::from_millis(50)).map(|r| r.0).unwrap_or_else(|e| e.into_inner().0);
        }
    }

    fn setting_raw(&self, k: &str) -> f64 {
        crate::importdxf::parse_float(&self.io.w.setting(k).unwrap_or_default())
    }

    /// Zielhöhe beim Anheben (Maschinen-Z) – lift_z in tcflow.rs
    pub fn lift_z(&self) -> f64 {
        if self.io.w.setting("$22").is_none() {
            self.io.send_and_wait("$$", 5000.0, true);
        }
        let homing = i32_of(self.setting_raw("$22")) & 1;
        let z_down = i32_of(self.setting_raw("$23")) & 4;
        let p27 = self.setting_raw("$27");
        let top = (homing != 0 && z_down == 0).then(|| -(if p27.is_finite() { p27 } else { 1.0 }).max(1.0));
        let lift = self.sn("tcLift");
        if lift == 1.0 {
            if let Some(top) = top {
                return top;
            }
        }
        if lift == 1.0 {
            let first = {
                let mut g = self.sh.lock();
                !std::mem::replace(&mut g.no_top_logged, true)
            };
            if first {
                self.log(self.tv("tc.log.noTop", &[("z", js_num(self.sn("tcWorkZ")))]));
            }
        }
        let z = if lift == 1.0 || lift == 3.0 { self.sn("tcWorkZ") + (self.mpos(2) - self.wpos(2)) } else { self.sn("tcSafe") };
        match top {
            Some(top) => z.min(top),
            None => z,
        }
    }

    /// Z auf die sichere Höhe – nur nach oben, nie runter
    pub fn go_safe(&self) -> R<bool> {
        self.bail()?;
        self.io.fresh_status();
        let z = self.lift_z();
        if self.mpos(2) >= z - 0.01 {
            return Ok(true);
        }
        self.log(self.tv("tc.log.safe", &[("z", to_fixed(z, 2))]));
        Ok(self.step(&format!("$J=G53 G21 Z{} F{}", f3(z), js_num(self.feed()))) && self.settled())
    }

    fn move_xy(&self, x: f64, y: f64) -> R<bool> {
        self.bail()?;
        self.io.fresh_status();
        if (self.mpos(0) - x).abs() < 0.005 && (self.mpos(1) - y).abs() < 0.005 {
            return Ok(true);
        }
        Ok(self.io.step(&format!("$J=G53 G21 X{} Y{} F{}", f3(x), f3(y), js_num(self.feed())), 10000.0) && self.io.settled(120000.0))
    }

    /// Werkzeug am festen Sensor messen: Maschinen-Z beim Kontakt oder None (Z-Nullpunkt dabei nicht verändert)
    pub fn measure_at_sensor(&self) -> R<Option<f64>> {
        if self.sn("sensorSet") == 0.0 || self.sn("sensorSet").is_nan() {
            self.log(self.t("pr.sensorNotSet"));
            return Ok(None);
        }
        if !self.go_safe()? {
            return Ok(None);
        }
        self.log(self.tv("pr.phaseTravel", &[("x", js_num(self.sn("sx"))), ("y", js_num(self.sn("sy")))]));
        if !self.move_xy(self.sn("sx"), self.sn("sy"))? {
            return Ok(None);
        }
        // zügig bis zur Start-Höhe über dem Sensor (nur wenn tiefer als jetzt; der Wächter hält bei Kontakt an)
        if self.sn("tcSz") < self.mpos(2) - 0.05 {
            let line = format!("$J=G53 G21 Z{} F{}", f3(self.sn("tcSz")), js_num(self.feed().min(1000.0)));
            if !self.step(&line) || !self.settled() {
                return Ok(None);
            }
        }
        if self.contact() {
            self.log(self.t("pr.alreadyTriggered"));
            return Ok(None);
        }
        let Some(z) = self.io.touch_at(&self.s, self.sn("tcTravel").max(1.0), false) else { return Ok(None) };
        if !self.io.lift_up(&self.s, true) {
            return Ok(None);
        }
        if !self.go_safe()? {
            return Ok(None);
        }
        Ok(Some(z))
    }

    /// Zustand des G-Code-Programms ($G). Bleibt die Antwort aus, einmal nachfragen; dann ist hier Schluss: Ohne sie weiß
    /// niemand, ob die Spindel lief – der Job ginge sonst mit stehender Spindel weiter
    fn parser_state(&self) -> R<String> {
        let (n0, _) = self.io.w.last_gc();
        for _ in 0..2 {
            self.bail()?;
            self.io.send_and_wait("$G", 3000.0, true);
            let (n1, g) = self.io.w.last_gc();
            if n1 != n0 {
                return Ok(g);
            }
        }
        self.bail()?;
        Err(E::Fail("$G".into()))
    }

    /// Lage vor dem Wechsel und Programm-Zustand
    pub fn read_start(&self) -> R<Start> {
        self.bail()?;
        self.io.fresh_status();
        self.io.fresh_status();
        let (x, y, wz) = (self.mpos(0), self.mpos(1), self.wpos(2));
        let gc = self.parser_state()?;
        Ok(Start { x, y, wz, gc })
    }

    /// Umrichter am Kühlmittel-Ausgang: vor M5 auch M9
    pub(crate) fn spindle_stop(&self) -> R<()> {
        if self.spin.m8 {
            self.must(self.step("M9"), "M9")?;
        }
        self.must(self.step("M5"), "M5")
    }
    /// Spindel wieder an wie vorher, dann warten – mindestens `least` Sekunden
    fn spindle_restart(&self, sp: &str, gc: &str, least: f64) -> bool {
        let m8 = self.spin.m8 && has_word(gc, "M8");
        let wait = if self.spin.wait > least { self.spin.wait } else { least };
        self.step(sp) && (!m8 || self.step("M8")) && self.step(&format!("G4 P{}", js_num(wait)))
    }

    /// Job weiter (jobResume) – nur, wenn nichts abgebrochen ist
    fn job_resume(&self) -> R<()> {
        self.bail()?;
        self.io.m.resume_job().map_err(E::Fail)
    }

    /// Zurück: erst sicher hoch, dann XY, dann auf die alte Werkstück-Höhe (mit dem neuen Nullpunkt, nie höher als jetzt)
    pub fn return_to(&self, start: &Start) -> R<()> {
        let ok = self.go_safe()?;
        self.must(ok, "safe")?;
        let ok = self.move_xy(start.x, start.y)?;
        self.must(ok, "back")?;
        self.io.fresh_status();
        self.io.fresh_status();
        let wco = self.mpos(2) - self.wpos(2);
        let target = (start.wz + wco).min(self.mpos(2));
        // Stand der Fräser beim Wechsel IM Material: nicht wieder runter (Ausnahme relative Maße G91)
        let g91 = has_word(&start.gc, "G91");
        if start.wz < 0.0 && !g91 {
            self.log(self.tv("tc.log.stayHigh", &[("z", to_fixed(start.wz, 2))]));
        } else if target < self.mpos(2) - 0.05 {
            let ok = self.step(&format!("$J=G53 G21 Z{} F{}", f3(target), js_num(self.feed()))) && self.settled();
            self.must(ok, "z")?;
        }
        // Programm-Zustand wieder herstellen (die Antast-Routine endet mit G90, G10 brauchte G21)
        if g91 {
            self.must(self.step("G91"), "G91")?;
        }
        if has_word(&start.gc, "G20") {
            self.must(self.step("G20"), "G20")?;
        }
        Ok(())
    }

    /// Werkzeugwechsel mit festem Sensor ("sensor") oder Tastplatte ("plate") – run() in tcflow.rs; mit `slot` legt die
    /// Reihe das alte Werkzeug ab und holt das neue (tcmag.rs), statt auf den Nutzer zu warten
    pub fn run(&self, mode: &str, from: Option<Start>, slot: Option<crate::magazine::Slot>) -> R<()> {
        let mut onward = false;
        let start = match from {
            Some(s) => s,
            None => self.read_start()?,
        };
        let gc = start.gc.clone();
        let sp = spindle_of(&gc);
        let label = {
            let mut g = self.sh.lock();
            g.spindle = sp.clone();
            tool_label(&g.tool)
        };
        self.log(self.tv("tc.log.start", &[("tool", label)]));
        self.spindle_stop()?;
        if !sp.is_empty() {
            self.io.sleep(3000.0); // auslaufen lassen
        }
        let ok = self.go_safe()?;
        self.must(ok, "safe")?;

        let swap_pos = || -> R<()> {
            self.set_state("travel", "");
            let (x, y) = if self.sn("tcPos") != 0.0 && !self.sn("tcPos").is_nan() { (self.sn("tcX"), self.sn("tcY")) } else { (start.x, start.y) };
            let ok = self.move_xy(x, y)?;
            self.must(ok, "travel")
        };

        if mode == "sensor" {
            if self.sh.lock().ref_z.is_none() {
                self.set_state("measureRef", "");
                self.log(self.t("tc.log.ref"));
                let z = self.measure_at_sensor()?;
                self.must(z.is_some(), &self.t("tc.err.ref"))?;
                self.sh.lock().ref_z = z;
            }
            let mut a = match &slot {
                Some(slot) => {
                    onward = crate::magazine::runs_on(&self.mag_io()?.get(), slot);
                    self.atc_swap(Some(slot))?;
                    self.set_state("probing", "");
                    "go".to_string()
                }
                None => {
                    swap_pos()?;
                    self.wait_user("waitSwap", "")
                }
            };
            loop {
                if a == "cancel" {
                    return Err(E::Cancel);
                }
                if a == "skip" {
                    // Nutzer hat selbst genullt – alte Referenz passt nicht mehr
                    let mut g = self.sh.lock();
                    g.ref_z = None;
                    g.drift_ref = None;
                    break;
                }
                self.set_state("probing", "");
                let z = self.measure_at_sensor()?;
                self.bail()?;
                if let Some(z) = z {
                    let delta = z - self.sh.lock().ref_z.unwrap_or(f64::NAN);
                    self.io.fresh_status();
                    self.io.fresh_status();
                    let v = self.wpos(2) - delta;
                    let ok = self.step("G21") && self.step(&format!("G10 L20 P0 Z{}", f3(v)));
                    self.must(ok, "G10")?;
                    {
                        let mut g = self.sh.lock();
                        g.ref_z = Some(z);
                        g.delta = Some(delta);
                        g.drift_ref = None;
                    }
                    self.log(self.tv("tc.log.delta", &[("d", to_fixed(delta, 3))]));
                    break;
                }
                onward = false; // etwas war nicht in Ordnung: vor dem Weitermachen fragen
                a = self.wait_user("failed", &self.t("tc.err.measure"));
            }
        } else {
            swap_pos()?;
            let mut a = self.wait_user("waitPlate", "");
            loop {
                if a == "cancel" {
                    return Err(E::Cancel);
                }
                if a == "skip" {
                    let mut g = self.sh.lock();
                    g.ref_z = None;
                    g.drift_ref = None;
                    break;
                }
                if self.contact() {
                    a = self.wait_user("waitPlate", &self.t("pr.alreadyTriggered"));
                    continue;
                }
                self.set_state("probing", "");
                let z = self.io.touch_at(&self.s, self.sn("tcTravel").max(1.0), false);
                self.bail()?;
                if z.is_some() {
                    let plate = self.sn("plate");
                    let ok = self.step("G21") && self.step(&format!("G10 L20 P0 Z{}", f3(plate)));
                    self.must(ok, "G10")?;
                    {
                        let mut g = self.sh.lock();
                        g.z_set = Some(plate);
                        g.ref_z = None; // Sensor-Referenz gehört zum alten Werkzeug
                        g.drift_ref = None;
                    }
                    self.log(self.tv("pr.plateDone", &[("d", js_num(plate))]));
                    let ok = self.io.lift_up(&self.s, true);
                    self.must(ok, "lift")?;
                    if self.wait_user("waitRemove", "") == "cancel" {
                        return Err(E::Cancel);
                    }
                    break;
                }
                a = self.wait_user("failed", &self.t("tc.err.measure"));
            }
        }

        self.set_state("returning", "");
        if slot.is_some() {
            let ok = self.up_to(self.mag_io()?.get().z_clear)?;
            self.must(ok, "up")?; // nicht auf Sensor-Höhe quer über die Werkzeugreihe
        }
        self.return_to(&start)?;
        self.io.stop_guard();

        if !onward && self.wait_user("waitResume", "") != "go" {
            return Err(E::Cancel);
        }
        self.bail()?;
        if !sp.is_empty() {
            self.log(self.tv("tc.log.spindle", &[("s", sp.clone())]));
            let ok = self.spindle_restart(&sp, &gc, 2.0);
            self.must(ok, "spindle")?;
        }
        self.set_state("idle", "");
        self.job_resume()?;
        self.log(self.t("tc.log.resumed"));
        Ok(())
    }

    /// Nachmessen: Referenz beim ersten Mal, danach Z-Nullpunkt um die Abweichung verschieben (run_drift)
    pub fn run_drift(&self, sensor: bool) -> R<()> {
        let start = self.read_start()?;
        let gc = start.gc.clone();
        let sp = spindle_of(&gc);
        self.sh.lock().spindle = sp.clone();
        self.spindle_stop()?;
        if !sp.is_empty() {
            self.io.sleep(3000.0);
        }
        let ok = self.go_safe()?;
        self.must(ok, "safe")?;
        let rf = {
            let g = self.sh.lock();
            if sensor {
                g.ref_z
            } else {
                g.drift_ref
            }
        };
        let mut a = "go".to_string();
        if !sensor {
            self.set_state("travel", "");
            let ok = self.move_xy(self.sn("tcX"), self.sn("tcY"))?;
            self.must(ok, "travel")?;
            a = self.wait_user("waitPlate", "");
        }
        loop {
            if a == "cancel" {
                return Err(E::Cancel);
            }
            if a == "skip" {
                self.log(self.t("dr.log.skipped")); // Z bleibt, wie es ist
                break;
            }
            if !sensor && self.contact() {
                a = self.wait_user("waitPlate", &self.t("pr.alreadyTriggered"));
                continue;
            }
            self.set_state("probing", "");
            let z = if sensor {
                self.measure_at_sensor()?
            } else {
                let z = self.io.touch_at(&self.s, self.sn("tcTravel").max(1.0), false);
                if z.is_some() {
                    let ok = self.io.lift_up(&self.s, true);
                    self.must(ok, "lift")?;
                }
                z
            };
            self.bail()?;
            let Some(z) = z else {
                a = self.wait_user("failed", &self.t("tc.err.measure"));
                continue;
            };
            self.sh.lock().drift_at = Some(Instant::now());
            let Some(rf) = rf else {
                {
                    let mut g = self.sh.lock();
                    if sensor {
                        g.ref_z = Some(z);
                    } else {
                        g.drift_ref = Some(z);
                    }
                }
                self.log(self.tv("dr.log.ref", &[("z", to_fixed(z, 3))]));
                break;
            };
            let delta = z - rf;
            self.sh.lock().delta = Some(delta);
            // ungewöhnlich viel: nicht einfach übernehmen (falsche Stelle, Span auf dem Sensor …)
            if delta.abs() > DRIFT_MAX {
                a = self.wait_user("failed", &self.tv("dr.tooBig", &[("d", to_fixed(delta, 3)), ("max", js_num(DRIFT_MAX))]));
                continue;
            }
            self.io.fresh_status();
            self.io.fresh_status();
            let v = self.wpos(2) - delta;
            let ok = self.step("G21") && self.step(&format!("G10 L20 P0 Z{}", f3(v)));
            self.must(ok, "G10")?;
            {
                let mut g = self.sh.lock();
                if sensor {
                    g.ref_z = Some(z);
                } else {
                    g.drift_ref = Some(z);
                }
            }
            self.log(self.tv("dr.log.delta", &[("d", to_fixed(delta, 3))]));
            break;
        }
        if !sensor && self.wait_user("waitRemove", "") == "cancel" {
            return Err(E::Cancel);
        }
        self.set_state("returning", "");
        self.return_to(&start)?;
        self.io.stop_guard();
        // Handtaster: man steht ohnehin an der Maschine – erst nach Bestätigung weiter; Sensor: läuft allein weiter
        if !sensor && self.wait_user("waitResume", "") != "go" {
            return Err(E::Cancel);
        }
        if !sp.is_empty() {
            let ok = self.spindle_restart(&sp, &gc, 3.0);
            self.must(ok, "spindle")?;
        }
        self.set_state("idle", "");
        self.job_resume()?;
        self.log(self.t("dr.log.resumed"));
        Ok(())
    }

    /// Fehler behandeln wie on_error in tcflow.rs: der Abbruch selbst (Stopp des Jobs) geschieht im Fenster
    pub fn on_error(&self, e: E, stop_job: bool) {
        let cancelled = self.cancelled();
        let reason = match e {
            E::Fail(v) if !cancelled => Some(self.tv("tc.err.step", &[("e", v)])),
            _ if self.tripped() && self.sh.lock().state != "aborted" => Some(self.t("tc.why.guard")),
            _ => None,
        };
        if let Some(r) = reason {
            self.sh.lock().abort_req = Some((r, stop_job));
            (self.wake)();
        }
    }
}

/// Ablauf starten (start_run): Wächter an, im eigenen Faden laufen lassen, danach Wächter aus
pub fn spawn(f: Flow, what: impl FnOnce(&Flow) -> R<()> + Send + 'static) -> std::thread::JoinHandle<()> {
    {
        let mut g = f.sh.lock();
        g.cancelled = false;
        g.running = true;
        g.state = "parking".into();
        g.msg.clear();
    }
    f.io.start_guard();
    std::thread::spawn(move || {
        if let Err(e) = what(&f) {
            f.on_error(e, true);
        }
        f.io.stop_guard();
        let mut g = f.sh.lock();
        g.pending = false;
        g.running = false;
        drop(g);
        (f.wake)();
    })
}

/// Von Hand: erst Z hoch, dann den Hinweis zeigen (manual_lift). Geht das Anheben nicht, bleibt es beim Hinweis.
pub fn manual_lift(f: Flow) -> std::thread::JoinHandle<()> {
    {
        let mut g = f.sh.lock();
        g.cancelled = false;
        g.running = true;
        g.state = "parking".into();
        g.msg.clear();
    }
    f.io.start_guard();
    std::thread::spawn(move || {
        let r: R<()> = (|| {
            let st = f.read_start()?;
            let ok = f.go_safe()?;
            f.must(ok, "safe")?;
            f.sh.lock().manual_start = Some(st);
            f.io.stop_guard();
            f.set_state("manual", "");
            Ok(())
        })();
        if let Err(e) = r {
            f.io.stop_guard();
            if !f.cancelled() {
                if f.tripped() {
                    f.sh.lock().abort_req = Some((f.t("tc.why.guard"), true));
                } else if !f.io.stopped() {
                    let msg = match e {
                        E::Cancel => "Error".to_string(),
                        E::Fail(v) => v,
                    };
                    f.log(f.tv("tc.err.lift", &[("e", msg)]));
                    f.set_state("manual", "");
                }
            }
        }
        f.sh.lock().running = false;
        (f.wake)();
    })
}

/// Von Hand weiter (tcf_manual_resume): war angehoben, erst zurück an die alte Stelle, dann Job weiter
pub fn manual_resume(f: Flow, st: Start) -> std::thread::JoinHandle<()> {
    {
        let mut g = f.sh.lock();
        g.cancelled = false;
        g.running = true;
        g.state = "returning".into();
        g.msg.clear();
    }
    f.io.start_guard();
    std::thread::spawn(move || {
        match f.return_to(&st) {
            Err(e) => {
                f.on_error(e, true);
                f.io.stop_guard();
            }
            Ok(()) => {
                f.io.stop_guard();
                f.set_state("idle", "");
                if let Err(E::Fail(e)) = f.job_resume() {
                    f.log(format!("{} {e}", f.t("log.error")));
                }
            }
        }
        f.sh.lock().running = false;
        (f.wake)();
    })
}

/// „Referenz messen“ ohne Job (tcf_measure_reference, nach der Rückfrage)
pub fn measure_reference(f: Flow) -> std::thread::JoinHandle<()> {
    {
        let mut g = f.sh.lock();
        g.ref_busy = true;
        g.cancelled = false;
        g.running = true;
    }
    f.io.start_guard();
    std::thread::spawn(move || {
        let r = f.measure_at_sensor();
        if let Ok(Some(z)) = r {
            f.sh.lock().ref_z = Some(z);
            f.log(f.tv("tc.log.refDone", &[("z", to_fixed(z, 3))]));
        }
        f.io.stop_guard();
        if f.io.connected() && !f.tripped() && !f.io.stopped() {
            f.io.g90_quiet();
        }
        if f.tripped() {
            f.log(f.t("pr.unlockHint"));
        }
        if let Err(E::Fail(e)) = r {
            f.log(format!("{} {e}", f.t("log.error")));
        }
        let mut g = f.sh.lock();
        g.ref_busy = false;
        g.running = false;
        drop(g);
        (f.wake)();
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::mach::Link;
    use crate::machine::RT_STATUS;
    use std::thread::JoinHandle;

    fn en() -> Texts {
        Texts::new("en")
    }

    /// Schein-GRBL, verbunden, erster Statusbericht da
    fn setup(contact: Contact) -> (Link, Board) {
        let (b, rd, wr) = Board::start([-100.0, -100.0, -5.0], [-200.0, -150.0, -40.0], contact);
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

    /// Job starten und bis zum Werkzeugwechsel laufen lassen (machine-job-toolchange, wie im Fenster über `poll`)
    fn run_to_change(link: &mut Link, lines: &[&str]) -> (String, Option<u32>, bool) {
        link.start_job(lines.iter().map(|s| s.to_string()).collect()).unwrap();
        let t0 = Instant::now();
        loop {
            let _ = link.poll(&en());
            if let Some(tc) = link.tool_change.take() {
                return tc;
            }
            assert!(t0.elapsed() < Duration::from_secs(60), "no tool change");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn flow(link: &Link, set: &[(&str, f64)]) -> (Flow, Arc<Mutex<Vec<String>>>) {
        let out = Arc::new(Mutex::new(vec![]));
        let o = out.clone();
        let io = Pio::new(link.handle().unwrap(), link.watch.clone(), link.stop_counter(), en(), Box::new(move |s| o.lock().unwrap().push(s)));
        let mut s = ProbeSet::load(None);
        for (k, v) in set {
            s.set(k, *v);
        }
        (Flow { io, sh: Arc::new(Shared::default()), s, spin: Setting::default(), wake: Box::new(|| {}), mag: None }, out)
    }

    /// warten, bis der Ablauf auf einen Klick in diesem Schritt wartet
    fn wait_for(sh: &Shared, st: &str, h: &JoinHandle<()>) {
        let t0 = Instant::now();
        loop {
            {
                let g = sh.lock();
                if g.pending && g.state == st {
                    return;
                }
            }
            assert!(!h.is_finished(), "flow ended before {st}: {:?}", sh.lock());
            assert!(t0.elapsed() < Duration::from_secs(120), "never reached {st}: {:?}", sh.lock());
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn join(h: JoinHandle<()>) {
        let t0 = Instant::now();
        while !h.is_finished() {
            assert!(t0.elapsed() < Duration::from_secs(120), "flow does not end");
            std::thread::sleep(Duration::from_millis(10));
        }
        h.join().unwrap();
    }

    /// bis der Job zu Ende ist (letzte Zeile bestätigt)
    fn job_done(link: &mut Link) {
        let t0 = Instant::now();
        while link.last_done.is_none() {
            let _ = link.poll(&en());
            assert!(t0.elapsed() < Duration::from_secs(60), "job does not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn after<'a>(all: &'a [String], first: &str) -> &'a [String] {
        let i = all.iter().position(|l| l == first).unwrap_or_else(|| panic!("{first} not in {all:?}"));
        &all[i..]
    }

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn words_and_spindle_like_the_app() {
        assert_eq!(spindle_of("G0 G54 G17 G21 G90 G94 M3 M9 T0 F0 S12000"), "M3 S12000");
        assert_eq!(spindle_of("G0 G54 G17 G21 G90 G94 M4 M8 T0 F0 S0.5"), "M4 S0.5");
        assert_eq!(spindle_of("G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S12000"), "");
        assert!(has_word("G0 G91 M8", "G91") && has_word("M3 M8", "M8") && !has_word("M30 G910", "G91"));
        let tx = en();
        let note = crate::jobtext::ascii(&tx.tv("gc.toolChange", &[("i", "2".into()), ("name", "6 mm Fraeser".into()), ("d", "6".into())]));
        assert_eq!(parse_tool_note(&note), Some(("6 mm Fraeser".into(), Some(6.0))));
        assert_eq!(parse_tool_note("just a pause"), None);
        assert!(is_drift_note(&crate::jobtext::ascii(&Texts::new("de").t("gc.remeasure"))));
        let t = tool_info(&note, Some(2), &[]);
        assert_eq!(tool_label(&t), "T2 · 6 mm Fraeser · Ø 6 mm");
        let tools = vec![serde_json::json!({ "name": "VHM 3", "diameter": 3.175 })];
        assert_eq!(tool_label(&tool_info("", Some(1), &tools)), "T1 · VHM 3 · Ø 3.175 mm");
    }

    /// Tastplatte, ganzer Ablauf: genau die Zeilen, die tcflow.rs der App schickt (aus dem Code abgelesen) –
    /// $G, M5, $$ (Grenzen unbekannt), Z hoch, antasten wie probeio, G21 + G10 L20 P0 Z20, um `lift` hoch,
    /// zurück (erst hoch, dann auf die alte Werkstück-Höhe mit dem neuen Nullpunkt), dann geht der Job weiter
    #[test]
    fn plate_change_sends_what_the_app_sends() {
        let (mut link, b) = setup(Box::new(|p: [f64; 3]| p[2] <= -30.0));
        let (note, tool, m6) = run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        assert_eq!((note.as_str(), tool, m6), ("", Some(2), true));
        let (f, out) = flow(&link, &[("tcMode", 2.0), ("tcLift", 0.0)]);
        let sh = f.sh.clone();
        let h = spawn(f, |f| f.run("plate", None, None));
        wait_for(&sh, "waitPlate", &h);
        assert_eq!(b.lines(), v(&["G21", "$G", "M5", "$$", "$J=G53 G21 Z-2.000 F1500"]));
        sh.answer("go");
        wait_for(&sh, "waitRemove", &h);
        sh.answer("go");
        wait_for(&sh, "waitResume", &h);
        assert!(!link.watch.guard().on, "guard off before the user resumes");
        sh.answer("go");
        join(h);
        job_done(&mut link);
        let wco = b.wco()[2];
        let back = format!("$J=G53 G21 Z{} F1500", to_fixed(35.0 + wco, 3));
        let want = v(&[
            "G21", "$G", "M5", "$$", "$J=G53 G21 Z-2.000 F1500",
            "$J=G91 G21 Z-80.000 F150", "<0x85>", "$J=G91 G21 Z2 F300", "$J=G91 G21 Z-3.000 F25", "<0x85>", "G90",
            "G21", "G10 L20 P0 Z20.000", "$J=G91 G21 Z10.000 F1000",
            "$J=G53 G21 Z-2.000 F1500", &back,
            "G1 X5 F600",
        ]);
        // LOOSE (gemessen 15.12.2026): unter hoher Last meldet das Schein-Board den Kontakt verspätet als noch
        // geschlossen; touch_at hebt dann absichtlich noch einmal um 2 mm (wie pseq.rs, höchstens 8 mm). Solche
        // Wiederholungen direkt nach der ersten Z2-Zeile zählen nicht als Fehler – alles andere bleibt genau.
        let mut got = b.lines();
        let lift = "$J=G91 G21 Z2 F300";
        if let Some(i) = got.iter().position(|l| l == lift) {
            let extra = got[i + 1..].iter().take_while(|l| *l == lift).count();
            assert!(extra <= 3, "too many lifts: {got:?}");
            got.drain(i + 1..i + 1 + extra);
        }
        assert_eq!(got, want);
        // LOOSE (gemessen 15.12.2026: −50,26 unter hoher Last): das Schein-Board fährt bei verspäteter Statusmeldung
        // etwas weiter, bevor der Kontakt gesehen wird – wie beim Höhenkarten-Test nur die Höhe mit 0,5 mm Spiel
        assert!((wco - (-50.0)).abs() < 0.5, "{wco}");
        let log = out.lock().unwrap().clone();
        let tx = en();
        assert!(log.contains(&tx.tv("tc.log.start", &[("tool", "?".into())])), "{log:?}");
        assert!(log.contains(&tx.tv("pr.plateDone", &[("d", "20".into())])), "{log:?}");
        assert!(log.contains(&tx.t("tc.log.resumed")), "{log:?}");
        let g = sh.lock();
        assert_eq!((g.state.as_str(), g.z_set, g.abort_req.is_none()), ("idle", Some(20.0), true));
        link.close_blocking();
    }

    /// Spindel lief (M3 S12000): aus, auslaufen, „Z selbst gesetzt“, zurück, dann M3 S12000 und G4 P2 vor dem Job
    #[test]
    fn spindle_comes_back_like_before() {
        let (mut link, b) = setup(Box::new(|_| false));
        run_to_change(&mut link, &["G21", "M3 S12000", "M6 T2", "G1 X5 F600"]);
        let (f, _) = flow(&link, &[("tcMode", 2.0), ("tcLift", 0.0)]);
        let sh = f.sh.clone();
        let h = spawn(f, |f| f.run("plate", None, None));
        wait_for(&sh, "waitPlate", &h);
        assert_eq!(sh.lock().spindle, "M3 S12000");
        sh.answer("skip");
        wait_for(&sh, "waitResume", &h);
        sh.answer("go");
        join(h);
        job_done(&mut link);
        let want = v(&["G21", "M3 S12000", "$G", "M5", "$$", "$J=G53 G21 Z-2.000 F1500", "$J=G53 G21 Z-5.000 F1500", "M3 S12000", "G4 P2", "G1 X5 F600"]);
        assert_eq!(b.lines(), want);
        link.close_blocking();
    }

    /// Das Board antwortet nicht auf $G: einmal nachfragen, dann ist Schluss – kein M5, keine Fahrt, der Job geht nicht weiter
    /// (vorher galt die Spindel als aus und blieb nach dem Wechsel stehen). Kommt die Antwort beim zweiten Mal, läuft es normal
    #[test]
    fn no_answer_about_the_spindle_stops_before_anything_moves() {
        for late in [false, true] {
            let (mut link, b) = setup(Box::new(|_| false));
            run_to_change(&mut link, &["G21", "M3 S12000", "M6 T2", "G1 X5 F600"]);
            if !late {
                b.sim.lock().unwrap().canned = vec![("$G".into(), String::new())];
            }
            let (f, _) = flow(&link, &[("tcMode", 2.0), ("tcLift", 0.0)]);
            let sh = f.sh.clone();
            // so lange das Board gesperrt ist, antwortet es auf nichts: 0,8 s Statusfragen, 3 s das erste $G
            let busy = late.then(|| b.sim.lock().unwrap());
            let h = spawn(f, |f| f.run("plate", None, None));
            if late {
                std::thread::sleep(Duration::from_millis(4600));
                drop(busy);
                wait_for(&sh, "waitPlate", &h);
                assert_eq!(sh.lock().spindle, "M3 S12000");
                link.stop().unwrap();
                join(h);
            } else {
                drop(busy);
                join(h);
                assert_eq!(b.lines(), v(&["G21", "M3 S12000", "$G", "$G"]));
                let (why, stop) = sh.lock().abort_req.clone().unwrap();
                assert!(why.contains("$G") && stop, "{why}");
            }
            link.close_blocking();
        }
    }

    /// Stopp mitten im Wechsel (wartet auf die Platte): Halt, Reset – und danach geht nichts mehr hinaus, auch kein Klick
    #[test]
    fn stop_in_the_middle_stays_stopped() {
        let (mut link, b) = setup(Box::new(|p: [f64; 3]| p[2] <= -30.0));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let (f, _) = flow(&link, &[("tcMode", 2.0), ("tcLift", 0.0)]);
        let sh = f.sh.clone();
        let h = spawn(f, |f| f.run("plate", None, None));
        wait_for(&sh, "waitPlate", &h);
        let n = b.lines().len();
        link.stop().unwrap();
        join(h);
        sh.answer("go");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(b.lines()[n..].to_vec(), v(&["<!>", "<0x18>"]));
        // der Faden selbst bittet um keinen weiteren Abbruch (das Fenster meldet tc.why.stopped beim Job-Ende)
        assert!(sh.lock().abort_req.is_none());
        let t0 = Instant::now();
        while link.last_done.is_none() {
            let _ = link.poll(&en());
            assert!(t0.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(link.last_aborted);
        assert!(sh.abort(&en().t("tc.why.stopped")));
        assert_eq!(sh.lock().state, "aborted");
        link.close_blocking();
    }

    /// Alarm, während der Ablauf antastet: die Suche endet, nichts setzt Z, der Job geht nicht weiter
    #[test]
    fn alarm_while_probing_sets_nothing() {
        let (mut link, b) = setup(Box::new(|_| false));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let (f, _) = flow(&link, &[("tcMode", 2.0), ("tcLift", 0.0), ("tcTravel", 60.0)]);
        let sh = f.sh.clone();
        let h = spawn(f, |f| f.run("plate", None, None));
        wait_for(&sh, "waitPlate", &h);
        sh.answer("go");
        let t0 = Instant::now();
        while !b.lines().iter().any(|l| l.starts_with("$J=G91 G21 Z-60")) {
            assert!(t0.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(100));
        b.raise_alarm(1);
        // wie tc_poll beim Alarm: abbrechen (der Job wird dort gestoppt)
        std::thread::sleep(Duration::from_millis(200));
        assert!(sh.abort(&en().tv("tc.why.alarm", &[("code", "1".into())])));
        link.stop().unwrap();
        join(h);
        std::thread::sleep(Duration::from_millis(300));
        let lines = b.lines();
        assert!(!lines.iter().any(|l| l.starts_with("G10") || l == "G1 X5 F600"), "{lines:?}");
        assert_eq!(sh.lock().state, "aborted");
        link.close_blocking();
    }

    /// Von Hand mit Anheben: $G, Z hoch (nur hoch: Höhe über Null 40 → Maschine 0, begrenzt auf −1 unter dem Schalter),
    /// Hinweis; „Weiter“ fährt zurück auf die alte Höhe und setzt den Job fort
    #[test]
    fn manual_lift_and_resume() {
        let (mut link, b) = setup(Box::new(|_| false));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let (f, _) = flow(&link, &[("tcMode", 0.0), ("tcLift", 3.0)]);
        let sh = f.sh.clone();
        join(manual_lift(f));
        assert_eq!(sh.lock().state, "manual");
        assert_eq!(b.lines(), v(&["G21", "$G", "$$", "$J=G53 G21 Z-1.000 F1500"]));
        let st = sh.lock().manual_start.take().unwrap();
        assert_eq!((st.x, st.y, st.wz), (-100.0, -100.0, 35.0));
        let (f, _) = flow(&link, &[("tcMode", 0.0), ("tcLift", 3.0)]);
        let f = Flow { sh: sh.clone(), ..f };
        join(manual_resume(f, st));
        job_done(&mut link);
        assert_eq!(b.lines(), v(&["G21", "$G", "$$", "$J=G53 G21 Z-1.000 F1500", "$J=G53 G21 Z-5.000 F1500", "G1 X5 F600"]));
        assert_eq!(sh.lock().state, "idle");
        link.close_blocking();
    }

    /// Z geht automatisch nur nach oben: steht Z schon höher als die sichere Höhe, fährt nichts
    #[test]
    fn lift_never_moves_down() {
        let (mut link, b) = setup(Box::new(|_| false));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let (f, _) = flow(&link, &[("tcMode", 0.0), ("tcLift", 0.0), ("tcSafe", -20.0)]);
        let sh = f.sh.clone();
        join(manual_lift(f));
        assert_eq!(sh.lock().state, "manual");
        assert_eq!(b.lines(), v(&["G21", "$G", "$$"]));
        link.stop().unwrap();
        link.close_blocking();
    }

    /// fester Sensor, erste Messung = Referenz des alten Werkzeugs, dann das neue; Z-Nullpunkt um die Differenz verschoben
    #[test]
    fn sensor_change_measures_reference_then_shifts_z() {
        // Sensor bei X 10 / Y 20 (Maschine), Oberkante −30; das neue Werkzeug ist 2 mm länger (Kontakt 2 mm höher)
        let longer = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let l2 = longer.clone();
        let (mut link, b) = setup(Box::new(move |p: [f64; 3]| {
            let top = if l2.load(std::sync::atomic::Ordering::SeqCst) { -28.0 } else { -30.0 };
            (p[0] - 10.0).abs() < 1.0 && (p[1] - 20.0).abs() < 1.0 && p[2] <= top
        }));
        run_to_change(&mut link, &["G21", "M6 T2", "G1 X5 F600"]);
        let set = [("tcMode", 1.0), ("tcLift", 0.0), ("sensorSet", 1.0), ("sx", 10.0), ("sy", 20.0), ("tcSz", -20.0), ("tcPos", 1.0), ("tcX", 0.0), ("tcY", -50.0)];
        let (f, out) = flow(&link, &set);
        let sh = f.sh.clone();
        let h = spawn(f, |f| f.run("sensor", None, None));
        wait_for(&sh, "waitSwap", &h);
        let r = sh.lock().ref_z.unwrap();
        // der Testrechner mit Windows meldet den Kontakt später (Schein-Board in Echtzeit)
        assert!((r - (-30.0)).abs() < if cfg!(windows) { 0.5 } else { 0.2 }, "{r}");
        longer.store(true, std::sync::atomic::Ordering::SeqCst);
        let wco0 = b.wco()[2];
        sh.answer("go");
        // wie in der App: ohne Magazin fragt auch der Sensor vor dem Weitermachen
        wait_for(&sh, "waitResume", &h);
        sh.answer("go");
        join(h);
        job_done(&mut link);
        let lines = b.lines();
        let d = sh.lock().delta.unwrap();
        assert!((d - 2.0).abs() < if cfg!(windows) { 0.5 } else { 0.3 }, "{d}");
        // Referenz: hoch, zum Sensor, schnell bis −20, antasten, hoch, sichere Höhe; dann zur Wechselposition
        let head = v(&["G21", "$G", "M5", "$$", "$J=G53 G21 Z-2.000 F1500", "$J=G53 G21 X10.000 Y20.000 F1500", "$J=G53 G21 Z-20.000 F1000", "$J=G91 G21 Z-80.000 F150"]);
        assert_eq!(lines[..head.len()].to_vec(), head, "{lines:?}");
        assert!(after(&lines, "$J=G53 G21 X0.000 Y-50.000 F1500").len() > 1);
        let g10: Vec<&String> = lines.iter().filter(|l| l.starts_with("G10")).collect();
        assert_eq!(g10.len(), 1, "{lines:?}");
        // neuer Nullpunkt: um die Differenz verschoben (Werkstück-Z vorher − Differenz)
        assert!((b.wco()[2] - (wco0 + d)).abs() < 0.01, "{} {} {d}", b.wco()[2], wco0);
        assert_eq!(lines.last().map(String::as_str), Some("G1 X5 F600"));
        let log = out.lock().unwrap().clone();
        assert!(log.contains(&en().t("tc.log.ref")), "{log:?}");
        link.close_blocking();
    }
}
