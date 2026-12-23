//! SPINDEL / LASER-TESTSCHUSS / BRENNER-TEST IM PROBESTÜCK (Reiter „Maschine → Werkzeug“) – wie src-ui/spindlew.rs mit
//! src/ui/spindlePanel.ts der App: Drehzahl, Richtung (mit „Drehrichtung umkehren“, rules.rs), Umrichter über M8 und
//! Wartezeit nach dem Spindelstart (spindlestart.rs), Spindel im pausierten Job über die Echtzeit-Bytes, Laser-Testschuss
//! (S-Wert und Zeilen aus core/src/laserfire.rs), Brenner-Test und Pilotzündung. Override-Regler und THC: ovpanel.rs.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – nicht an einer echten Maschine ausprobiert:
//!  - Feuern nur, solange die Maus auf dem Knopf gedrückt bleibt: aus beim Loslassen, beim Verlassen des Knopfs, wenn das
//!    Fenster den Fokus verliert oder verkleinert wird, beim Trennen, beim Job-Start und nach der Zeitgrenze. Ein neuer
//!    Schuss braucht ein neues Drücken. Die Tastatur feuert nie.
//!  - Zweite Zeitgrenze im eigenen Faden (fireGuard der App): schickt M5, falls das Fenster hängt.
//!  - Die Spindel bleibt wie in der App an, bis man sie ausschaltet (Fräsen braucht sie beim Fahren).
use crate::jsmath::js_num;
use crate::laserfire;
use crate::spindlestart::{self, Setting};
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{DANGER, MUTED, WARNING};
use crate::{rpsect, App};
use eframe::egui::{self, vec2, RichText};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const KEY_RPM: &str = "cnc_craft_spindle_rpm";
const KEY_DIR: &str = "cnc_craft_spindle_dir";
const KEY_INVERT: &str = "cnc_craft_spindle_invert";
const KEY_LF_POWER: &str = "cnc_craft_laser_test_power";
const KEY_LF_MAX: &str = "cnc_craft_laser_test_max";
const KEY_PILOT: &str = "cnc_craft_plasma_pilot_time";
const TORCH_MAX_MS: f64 = 3000.0;
/// GRBL: Spindel-Stopp im Halt, Kühlmittel umschalten
const RT_SPINDLE_STOP: u8 = 0x9E;
const RT_FLOOD_TOGGLE: u8 = 0xA0;

// ---------------------------------------------------------------- Rechnungen wie im Fenster der App

/// `parseFloat(s)` (Anfang der Zeichenkette)
pub fn parse_float(s: &str) -> f64 {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut end = 0;
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut digits = false;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits = true;
        end = i;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits = true;
            end = i;
        }
    }
    if digits && i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let k = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > k {
            end = j;
        }
    }
    if !digits {
        return if t.starts_with("Infinity") || t.starts_with("+Infinity") {
            f64::INFINITY
        } else if t.starts_with("-Infinity") {
            f64::NEG_INFINITY
        } else {
            f64::NAN
        };
    }
    t[..end].parse().unwrap_or(f64::NAN)
}
/// `parseFloat(s) || alt`
pub fn pf_or(s: &str, alt: f64) -> f64 {
    let v = parse_float(s);
    if v.is_nan() || v == 0.0 {
        alt
    } else {
        v
    }
}

/// Testleistung im Feld: 0,1 … 100 %
pub fn clean_power(s: &str) -> f64 {
    pf_or(s, 1.0).min(100.0).max(0.1)
}
/// Zeitgrenze im Feld: 1 … 30 s, ganze Sekunden
pub fn clean_max(s: &str) -> f64 {
    pf_or(s, 5.0).round().min(30.0).max(1.0)
}
/// Zeitgrenze beim Feuern (ms): wie im Fenster der App ohne Runden
pub fn fire_max_ms(s: &str) -> f64 {
    pf_or(s, 5.0).min(30.0).max(1.0) * 1000.0
}
/// Pilotzündung: 0,2 … 2 s
pub fn pilot_sec(s: &str) -> f64 {
    pf_or(s, 0.5).min(2.0).max(0.2)
}

/// Zeilen für „Spindel an“: Richtung (bei falscher Verkabelung vertauscht) mit Drehzahl, beim Umrichter über M8 dazu M8
pub fn on_lines(dir: &str, rpm: f64, inverted: bool, via_m8: bool) -> Vec<String> {
    let mut out = vec![format!("{} S{}", crate::rules::spindle_code(dir, inverted), js_num(rpm))];
    if via_m8 {
        out.push("M8".into());
    }
    out
}
/// Zeilen für „Spindel aus“ (M9 vor M5, sonst bliebe der Umrichter auf Lauf)
pub fn off_lines(via_m8: bool) -> Vec<String> {
    if via_m8 {
        vec!["M9".into(), "M5".into()]
    } else {
        vec!["M5".into()]
    }
}

/// Stand beim Feuern
pub struct FireCheck {
    /// Maus noch auf dem Knopf gedrückt (bei der Pilotzündung immer wahr)
    pub held: bool,
    /// Fenster hat den Fokus (None = unbekannt)
    pub focused: Option<bool>,
    pub minimized: Option<bool>,
    pub connected: bool,
    pub job: bool,
    pub elapsed_ms: f64,
    pub max_ms: f64,
}

/// Muss der Schuss enden? "timeout" (Meldung), sonst still: "release", "focus", "hidden", "conn", "job"
pub fn fire_stop(c: &FireCheck) -> Option<&'static str> {
    if !c.connected {
        return Some("conn");
    }
    if c.job {
        return Some("job");
    }
    if c.focused == Some(false) {
        return Some("focus");
    }
    if c.minimized == Some(true) {
        return Some("hidden");
    }
    if !c.held {
        return Some("release");
    }
    if c.elapsed_ms >= c.max_ms {
        return Some("timeout");
    }
    None
}

// ---------------------------------------------------------------- Zustand

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fire {
    Laser,
    Torch,
    Pilot,
}

struct Firing {
    what: Fire,
    t0: Instant,
    max_ms: f64,
    /// Meldung am Ende (Pilotzündung), sonst die Zeitgrenze
    done: Option<String>,
}

pub struct SpUi {
    loaded: bool,
    rpm: String,
    dir: &'static str,
    invert: bool,
    mill: Setting,
    wait: String,
    /// Spannmutter der gewählten Maschine, ihre Felder für eigene Maße und der Stand des Speichers dazu
    nut: crate::stickout::Nut,
    nut_size: [String; 2],
    nut_rev: Option<u64>,
    lf_power: String,
    lf_max: String,
    pilot: String,
    /// zuletzt selbst geschaltet (falls das Board kein „A:“ meldet)
    sp_on: &'static str,
    firing: Option<Firing>,
    /// Bild, in dem der Feuer-Knopf zuletzt gedrückt gemeldet wurde
    held_pass: u64,
    /// nach einem Schuss erst loslassen, bevor der nächste geht
    latch: bool,
    /// Kennung des laufenden Schusses für die zweite Zeitgrenze (0 = keiner)
    guard: Arc<AtomicU64>,
    torch_confirmed: bool,
    /// Brenner: Rückfrage offen (Text-Schlüssel, danach Pilotzündung?)
    torch_ask: Option<(&'static str, bool)>,
    was_connected: bool,
}

impl SpUi {
    /// Andere Maschine (slots.rs): was hier geschaltet wurde, gilt je Maschine; die Bestätigung für den Brenner neu
    pub fn swap_mach(&mut self, on: &mut &'static str, connected: bool) {
        std::mem::swap(&mut self.sp_on, on);
        (self.torch_confirmed, self.torch_ask, self.was_connected) = (false, None, connected);
    }
}

impl Default for SpUi {
    fn default() -> Self {
        SpUi {
            loaded: false,
            rpm: String::new(),
            dir: "M3",
            invert: false,
            mill: Setting::default(),
            wait: String::new(),
            nut: crate::stickout::Nut::default(),
            nut_size: Default::default(),
            nut_rev: None,
            lf_power: "1".into(),
            lf_max: "5".into(),
            pilot: "0.5".into(),
            sp_on: "",
            firing: None,
            held_pass: 0,
            latch: false,
            guard: Arc::new(AtomicU64::new(0)),
            torch_confirmed: false,
            torch_ask: None,
            was_connected: false,
        }
    }
}

impl SpUi {
    /// Schuss beginnen: Zeilen senden, zweite Zeitgrenze im eigenen Faden (fireGuard der App). Prüfen tut der Aufrufer.
    fn fire_begin(&mut self, link: &crate::mach::Link, what: Fire, lines: &[String], max_ms: f64, done: Option<String>) -> Result<(), String> {
        static TOKENS: AtomicU64 = AtomicU64::new(1);
        let token = TOKENS.fetch_add(1, Ordering::SeqCst);
        self.guard.store(token, Ordering::SeqCst);
        self.firing = Some(Firing { what, t0: Instant::now(), max_ms, done });
        if let Some(m) = link.any_handle() {
            let g = self.guard.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(max_ms as u64 + 250));
                // nur wenn genau dieser Schuss noch läuft: M5, falls das Fenster nicht mehr antwortet
                if g.compare_exchange(token, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() && m.is_alive() && !m.has_job() {
                    let _ = m.send_line("M5");
                }
            });
        }
        for l in lines {
            if let Err(e) = link.send(l) {
                self.fire_end(link);
                return Err(e);
            }
        }
        Ok(())
    }

    /// Schuss beenden: M5 (wenn möglich); false, wenn keiner lief
    fn fire_end(&mut self, link: &crate::mach::Link) -> bool {
        if self.firing.take().is_none() {
            return false;
        }
        self.guard.store(0, Ordering::SeqCst);
        if link.connected() && !link.has_job() {
            let _ = link.send("M5");
        }
        true
    }

    /// jedes Bild: muss der Schuss enden? Dann beenden; gibt den Grund und die Meldung am Ende (Pilot) bzw. die Zeitgrenze
    fn fire_tick(&mut self, link: &crate::mach::Link, held: bool, focused: Option<bool>, minimized: Option<bool>) -> Option<(&'static str, Option<String>, f64)> {
        let f = self.firing.as_ref()?;
        let c = FireCheck {
            held: f.what == Fire::Pilot || held,
            focused,
            minimized,
            connected: link.connected(),
            job: link.has_job(),
            elapsed_ms: f.t0.elapsed().as_secs_f64() * 1000.0,
            max_ms: f.max_ms,
        };
        let why = fire_stop(&c)?;
        let (done, max) = (f.done.clone(), f.max_ms);
        self.fire_end(link);
        Some((why, done, max))
    }
}

fn store(key: &str, v: String) -> Result<(), String> {
    let mut own = crate::natstore::Store::load();
    own.set(key, v);
    own.save()
}

impl App {
    fn sp_load(&mut self) {
        if self.b3.sp.loaded {
            return;
        }
        let st = crate::settings::Settings::load();
        let max = self.max_spindle();
        let sp = &mut self.b3.sp;
        sp.loaded = true;
        sp.rpm = st.get(KEY_RPM).filter(|s| !s.is_empty()).unwrap_or_else(|| js_num(max.min(12000.0)));
        sp.dir = if st.get(KEY_DIR).as_deref() == Some("M4") { "M4" } else { "M3" };
        sp.invert = st.get(KEY_INVERT).as_deref() == Some("1");
        sp.mill = spindlestart::stored(st.get(spindlestart::KEY).as_deref());
        sp.wait = js_num(sp.mill.wait);
        sp.lf_power = st.get(KEY_LF_POWER).filter(|s| !s.is_empty()).unwrap_or_else(|| "1".into());
        sp.lf_max = st.get(KEY_LF_MAX).filter(|s| !s.is_empty()).unwrap_or_else(|| "5".into());
        sp.pilot = st.get(KEY_PILOT).filter(|s| !s.is_empty()).unwrap_or_else(|| "0.5".into());
    }

    fn sp_save(&mut self, key: &str, v: String) {
        if let Err(e) = store(key, v) {
            self.log(self.tx.tv("nat.errSave", &[("e", e)]));
        }
    }

    fn mode(&self) -> String {
        self.project.bed_mode(self.project.active).to_string()
    }

    fn lathe_set(&self) -> Value {
        let st = crate::settings::Settings::load();
        crate::latheset::clean(&st.json("cnc_craft_lathe").unwrap_or(Value::Null))
    }

    /// Höchster S-Wert: $30 vom Board, sonst aus der gemerkten Maschine, sonst 1000; Drehbank nie über der Futter-Grenze
    pub fn max_spindle(&self) -> f64 {
        let s30 = self.link.settings.get("$30").map(|s| parse_float(s)).unwrap_or(f64::NAN);
        let mode = self.mode();
        let v = if s30 > 0.0 {
            s30
        } else {
            let st = crate::settings::Settings::load();
            crate::machprof::load(&st, &mode).and_then(|m| m.get("sMax").and_then(Value::as_f64)).filter(|v| *v > 0.0).unwrap_or(1000.0)
        };
        if mode == "lathe" {
            let lim = self.lathe_set()["job"]["maxRpm"].as_f64().unwrap_or(f64::NAN);
            return if lim.is_nan() { f64::NAN } else { v.min(lim) };
        }
        v
    }

    fn grbl(&self) -> bool {
        !self.link.firmware.as_deref().is_some_and(|f| f.starts_with("Marlin"))
    }

    fn acc(&self) -> Option<String> {
        self.link.watch.snap().acc
    }

    fn via_m8(&self) -> bool {
        match self.mode().as_str() {
            "lathe" => self.lathe_set()["out"]["spindle"] == "m8",
            "mill" => self.b3.sp.mill.m8,
            _ => false,
        }
    }

    /// Spindel der Fräse aus, auch in Schritt 2 (laserstepui.rs), wo dieser Reiter den Laser zeigt
    pub(crate) fn mill_off_lines(&mut self) -> Vec<String> {
        self.sp_load();
        off_lines(self.b3.sp.mill.m8)
    }

    /// M3 oder M4 (nach „Drehrichtung umkehren“) und ob der Umrichter an M8 hängt, für das Warmlaufen
    pub(crate) fn sp_code(&mut self) -> (String, bool) {
        self.sp_load();
        self.b3.sp.sp_on = self.b3.sp.dir;
        (crate::rules::spindle_code(self.b3.sp.dir, self.b3.sp.invert).to_string(), self.via_m8())
    }
    /// ein Ablauf hat sie ausgeschaltet
    pub(crate) fn sp_forget(&mut self) {
        self.b3.sp.sp_on = "";
    }

    fn spindle_running(&self) -> bool {
        match self.acc() {
            Some(a) if self.grbl() => a.contains('S') || a.contains('C'),
            _ => !self.b3.sp.sp_on.is_empty(),
        }
    }

    fn paused_grbl(&self) -> bool {
        self.link.job.as_ref().is_some_and(|j| j.paused) && self.grbl()
    }

    /// Test-Schuss, Brenner- oder Pilot-Test läuft
    pub(crate) fn sp_firing(&self) -> bool {
        self.b3.sp.firing.is_some()
    }

    /// Hand-Befehle gerade erlaubt? (canCommand: kein Job, kein anderer Ablauf)
    fn can_command(&self) -> bool {
        !self.link.has_job() && !self.probe.busy() && !self.runner.busy() && !self.b3.mac.running()
    }

    fn rt(&mut self, b: u8) -> bool {
        match self.link.handle().map(|m| m.realtime(b)) {
            Some(Ok(())) => true,
            Some(Err(e)) => {
                self.err_line(e);
                false
            }
            None => false,
        }
    }

    fn send_lines(&mut self, lines: &[String]) -> bool {
        for l in lines {
            if let Err(e) = self.link.send(l) {
                self.err_line(e);
                return false;
            }
        }
        true
    }

    fn sp_on_click(&mut self) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if self.link.has_job() {
            if self.paused_grbl() {
                if !self.spindle_running() {
                    self.log(self.tx.t("sp.resumeInHold"));
                    if !self.rt(RT_SPINDLE_STOP) {
                        return;
                    }
                    if self.via_m8() && !self.acc().is_some_and(|a| a.contains('F')) {
                        self.rt(RT_FLOOD_TOGGLE);
                    }
                }
            } else {
                self.log(self.tx.t("sp.jobRunning"));
            }
            return;
        }
        if !self.can_command() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        if self.link.watch.snap().state == "Alarm" {
            self.log(self.tx.t("m.unlockFirst"));
            return;
        }
        // Im Laser-Modus wäre „Spindel an“ ein Strahl, der im Stand mit voller Leistung brennt
        if self.grbl() && self.mode() == "mill" && crate::laserstep::tool_now(&self.link.settings) == crate::laserstep::Tool::Laser {
            self.log(self.tx.t("lst.no.spindle"));
            return;
        }
        let mut rpm = pf_or(&self.b3.sp.rpm, 0.0).round();
        let max = self.max_spindle();
        if rpm <= 0.0 || rpm.is_nan() {
            self.log(self.tx.t("sp.noRpm"));
            return;
        }
        if rpm > max {
            self.log(self.tx.tv("sp.clamped", &[("rpm", js_num(rpm)), ("max", js_num(max))]));
            rpm = max;
            self.b3.sp.rpm = js_num(max);
        }
        let dir = self.b3.sp.dir;
        self.b3.sp.sp_on = dir;
        let lines = on_lines(dir, rpm, self.b3.sp.invert, self.via_m8());
        self.send_lines(&lines);
    }

    fn sp_off_click(&mut self) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        // läuft sie gerade warm: der Ablauf schaltet sie aus und hört auf
        if self.probe.warm_live().is_some() {
            return self.warm_cancel();
        }
        if self.link.has_job() {
            if self.paused_grbl() {
                if self.spindle_running() {
                    self.log(self.tx.t("sp.stopInHold"));
                    if self.via_m8() && self.acc().is_some_and(|a| a.contains('F')) && !self.rt(RT_FLOOD_TOGGLE) {
                        return;
                    }
                    self.rt(RT_SPINDLE_STOP);
                }
            } else {
                self.log(self.tx.t("sp.jobRunning"));
            }
            return;
        }
        self.b3.sp.sp_on = "";
        let lines = off_lines(self.via_m8());
        self.send_lines(&lines);
    }

    // ------------------------------------------------------------ Feuern

    fn start_fire(&mut self, what: Fire, lines: Vec<String>, max_ms: f64, done: Option<String>) {
        if self.b3.sp.firing.is_some() {
            return;
        }
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if !self.can_command() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        let st = self.link.watch.snap().state;
        if !st.is_empty() && st != "Idle" {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", st)]));
            return;
        }
        // Fräs-Bett in Schritt 2: Ohne Laser-Modus ginge der Schuss an die Spindel, sie liefe an
        if what == Fire::Laser && self.project.laser_step() && crate::laserstep::tool_now(&self.link.settings) != crate::laserstep::Tool::Laser {
            self.log(self.tx.t("lst.no.fire"));
            return;
        }
        if lines.is_empty() {
            return;
        }
        if let Err(e) = self.b3.sp.fire_begin(&self.link, what, &lines, max_ms, done) {
            self.err_line(e);
        }
    }

    /// jedes Bild (vor dem Zeichnen): Schuss beenden, wenn er enden muss
    pub fn spindle_poll(&mut self, ctx: &egui::Context) {
        let conn = self.link.connected();
        if conn != self.b3.sp.was_connected {
            // verbunden oder getrennt: selbst Geschaltetes ist unbekannt
            self.b3.sp.was_connected = conn;
            self.b3.sp.sp_on = "";
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.b3.sp.latch = false;
        }
        if self.b3.sp.firing.is_none() {
            return;
        }
        let held = self.b3.sp.held_pass + 1 >= ctx.cumulative_pass_nr();
        let (focused, minimized) = ctx.input(|i| (i.viewport().focused, i.viewport().minimized));
        match self.b3.sp.fire_tick(&self.link, held, focused, minimized) {
            Some(("timeout", done, max_ms)) => {
                let why = done.unwrap_or_else(|| self.tx.tv("lf.timeout", &[("s", js_num((max_ms / 1000.0).round()))]));
                self.log(why);
            }
            Some(_) => {}
            None => ctx.request_repaint_after(Duration::from_millis(40)),
        }
    }

    /// Knopf zum Halten: feuert beim Drücken, meldet jedes Bild „noch gedrückt“
    fn hold_button(&mut self, ui: &mut egui::Ui, what: Fire, icon: &str, label: &str, tip: &str, enabled: bool) -> bool {
        let w = ui.available_width();
        let mine = self.b3.sp.firing.as_ref().filter(|f| f.what == what).map(|f| f.max_ms - f.t0.elapsed().as_secs_f64() * 1000.0);
        let text = match mine {
            Some(left) => format!("{label} {:.1} s", (left / 1000.0).max(0.0)),
            None => label.to_string(),
        };
        let kind = if mine.is_some() { Btn::Danger } else { Btn::Secondary };
        let r = theme::text_button(ui, &mut self.icons, kind, Slot::Flow(vec2(w, 28.0)), Some(icon), &text, enabled).on_hover_text(tip);
        let down = crate::press::held(&r);
        if down && mine.is_some() {
            self.b3.sp.held_pass = ui.ctx().cumulative_pass_nr();
        }
        // nur ein frisches Drücken startet (nach Zeitgrenze oder Abbruch erst loslassen)
        let start = down && mine.is_none() && self.b3.sp.firing.is_none() && !self.b3.sp.latch;
        if start {
            self.b3.sp.latch = true;
            self.b3.sp.held_pass = ui.ctx().cumulative_pass_nr();
        }
        start
    }

    // ------------------------------------------------------------ Bereich

    /// Spindel / Laser / Brenner oben im Reiter „Werkzeug“
    pub fn spindle_section(&mut self, ui: &mut egui::Ui) {
        self.sp_load();
        // not-ruida not-k40
        if matches!(self.proto_now(), "ruida" | "k40") {
            return;
        }
        let mode = self.mode();
        let title = match mode.as_str() {
            "laser" => "sp.titleLaser",
            "plasma" => "sp.titlePlasma",
            _ => "sp.titleMill",
        };
        let t = self.tx.t(title);
        rpsect::show(ui, title, &t, true, |ui| {
            let conn = self.link.connected();
            match mode.as_str() {
                "laser" => self.laser_block(ui, conn),
                "plasma" => self.torch_block(ui, conn),
                "plotter" => {}
                _ => self.spindle_block(ui, conn, &mode),
            }
            self.override_section(ui);
        });
        self.torch_dialog(ui.ctx());
    }

    fn row_field(&mut self, ui: &mut egui::Ui, label: &str, tip: &str, buf: &mut String) -> bool {
        rpsect::plain_row(ui, label, tip, |ui| ui.add(rpsect::field(buf)).on_hover_text(tip).lost_focus())
    }

    /// Spannmutter der gewählten Maschine (stickout.rs): für die Simulation und die Warnung „Mutter berührt das Material“
    fn nut_rows(&mut self, ui: &mut egui::Ui) {
        use crate::stickout::{self, Nut, NUTS};
        // andere Maschine gewählt: ihre Mutter holen (jedes Speichern zählt den Stand weiter)
        let rev = crate::natstore::rev();
        if self.b3.sp.nut_rev != Some(rev) {
            let n = stickout::load(&crate::settings::Settings::load());
            self.b3.sp.nut_size = [js_num(n.d), js_num(n.h)];
            (self.b3.sp.nut, self.b3.sp.nut_rev) = (n, Some(rev));
        }
        let old = self.b3.sp.nut.clone();
        let mut n = old.clone();
        let name = |tx: &crate::texts::Texts, id: &str| match id {
            "auto" => tx.t("nat.nut.auto"),
            "own" => tx.t("nat.nut.own"),
            _ => id.to_string(),
        };
        let tip = self.tx.t("nat.nut.tip");
        rpsect::plain_row(ui, &self.tx.t("nat.nut.title"), &tip, |ui| {
            rpsect::combo("sp-nut").selected_text(rpsect::combo_text(name(&self.tx, &n.id))).width(110.0).show_ui(ui, |ui| {
                for id in std::iter::once("auto").chain(NUTS.iter().map(|x| x.0)).chain(["own"]) {
                    let on = n.id == id;
                    if ui.selectable_label(on, name(&self.tx, id)).clicked() {
                        n.id = id.to_string();
                    }
                }
            })
        });
        if n.id == "own" {
            let mut size = std::mem::take(&mut self.b3.sp.nut_size);
            for (k, key) in ["nat.nut.d", "nat.nut.h"].into_iter().enumerate() {
                let l = self.tx.t(key);
                if self.row_field(ui, &l, &tip, &mut size[k]) {
                    let v = size[k].trim().replace(',', ".").parse::<f64>().ok();
                    let c = Nut::clean(Some(&serde_json::json!({ "id": "own", "d": if k == 0 { v } else { Some(n.d) }, "h": if k == 1 { v } else { Some(n.h) } })));
                    (n.d, n.h) = (c.d, c.h);
                    size[k] = js_num(if k == 0 { c.d } else { c.h });
                }
            }
            self.b3.sp.nut_size = size;
        }
        if n != old {
            let raw = stickout::to_store(&crate::settings::Settings::load(), &n);
            self.sp_save(stickout::KEY, raw);
            self.b3.sp.nut = n;
        }
    }

    fn spindle_block(&mut self, ui: &mut egui::Ui, conn: bool, mode: &str) {
        let w = ui.available_width();
        let max = self.max_spindle();
        let run = conn && self.spindle_running();
        let acc = self.acc();
        let ccw = match &acc {
            Some(a) if self.grbl() => a.contains('C') != self.b3.sp.invert,
            _ => self.b3.sp.sp_on == "M4",
        };
        let s_now = self.link.spindle.unwrap_or(0.0).round();
        let shown = if s_now != 0.0 && !s_now.is_nan() { js_num(s_now) } else { self.b3.sp.rpm.clone() };
        let text = if run { self.tx.tv(if ccw { "sp.runCcw" } else { "sp.runCw" }, &[("s", shown)]) } else { self.tx.t("sp.off") };
        ui.horizontal(|ui| {
            rpsect::badge(ui, &text, run);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(self.tx.tv("sp.max", &[("max", js_num(max))])).font(theme::mono(8.84)).color(MUTED));
            });
        });
        let mut rpm = std::mem::take(&mut self.b3.sp.rpm);
        let (l, t) = (self.tx.t("sp.rpm"), self.tx.t("sp.rpmTip"));
        if self.row_field(ui, &l, &t, &mut rpm) {
            self.sp_save(KEY_RPM, rpm.clone());
        }
        self.b3.sp.rpm = rpm;
        ui.horizontal(|ui| {
            let before = self.b3.sp.dir;
            let half = (w - 6.0) / 2.0;
            for (v, sign, key, tip) in [("M3", "↻", "sp.cw", "sp.cwTip"), ("M4", "↺", "sp.ccw", "sp.ccwTip")] {
                let t = format!("{sign} {}", self.tx.t(key));
                if rpsect::radio(ui, half, &t, self.b3.sp.dir == v).on_hover_text(self.tx.t(tip)).clicked() {
                    self.b3.sp.dir = v;
                }
            }
            if self.b3.sp.dir != before {
                let d = self.b3.sp.dir.to_string();
                self.sp_save(KEY_DIR, d);
            }
        });
        let mut inv = self.b3.sp.invert;
        if rpsect::check(ui, &self.tx.t("sp.invert"), &mut inv, true).on_hover_text(self.tx.t("sp.invertTip")).changed() {
            self.b3.sp.invert = inv;
            self.sp_save(KEY_INVERT, if inv { "1".into() } else { "0".into() });
            self.log(self.tx.t(if inv { "sp.invertOn" } else { "sp.invertOff" }));
        }
        if mode == "mill" {
            let mut m8 = self.b3.sp.mill.m8;
            if rpsect::check(ui, &self.tx.t("sp.m8"), &mut m8, true).on_hover_text(self.tx.t("sp.m8Tip")).changed() {
                self.b3.sp.mill.m8 = m8;
                let v = serde_json::to_string(&self.b3.sp.mill).unwrap_or_default();
                self.sp_save(spindlestart::KEY, v);
                self.log(self.tx.t(if m8 { "sp.m8On" } else { "sp.m8Off" }));
            }
            let mut wait = std::mem::take(&mut self.b3.sp.wait);
            let (l, t) = (self.tx.t("sp.wait"), self.tx.t("sp.waitTip"));
            if self.row_field(ui, &l, &t, &mut wait) {
                let v = spindlestart::clean_wait(wait.trim().replace(',', ".").parse::<f64>().unwrap_or(f64::NAN));
                self.b3.sp.mill.wait = v;
                wait = js_num(v);
                let s = serde_json::to_string(&self.b3.sp.mill).unwrap_or_default();
                self.sp_save(spindlestart::KEY, s);
                self.log(self.tx.tv("sp.waitSet", &[("s", js_num(v))]));
            }
            self.b3.sp.wait = wait;
            self.nut_rows(ui);
        }
        let can_now = conn && (self.can_command() || self.paused_grbl());
        let can_off = can_now || (conn && self.probe.warm_live().is_some());
        let mut on = false;
        let mut off = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = (w - 4.0) / 2.0;
            let (a, b) = (self.tx.t("sp.on"), self.tx.t("sp.offBtn"));
            on = theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(bw, 26.0)), Some("play"), &a, can_now).on_hover_text(self.tx.t("sp.onTip")).clicked();
            off = crate::press::now(&rpsect::stop_button(ui, &mut self.icons, vec2(bw, 26.0), &b, can_off).on_hover_text(self.tx.t("sp.offTip")));
        });
        if on {
            self.sp_on_click();
        }
        if off {
            self.sp_off_click();
        }
        if mode == "mill" {
            self.warm_row(ui);
        }
        rpsect::rule(ui);
    }

    fn laser_block(&mut self, ui: &mut egui::Ui, conn: bool) {
        let mut p = std::mem::take(&mut self.b3.sp.lf_power);
        let (l, t) = (self.tx.t("lf.power"), self.tx.t("lf.powerTip"));
        if self.row_field(ui, &l, &t, &mut p) {
            p = js_num(clean_power(&p));
            self.sp_save(KEY_LF_POWER, p.clone());
        }
        self.b3.sp.lf_power = p;
        let mut m = std::mem::take(&mut self.b3.sp.lf_max);
        let (l, t) = (self.tx.t("lf.max"), self.tx.t("lf.maxTip"));
        if self.row_field(ui, &l, &t, &mut m) {
            m = js_num(clean_max(&m));
            self.sp_save(KEY_LF_MAX, m.clone());
        }
        self.b3.sp.lf_max = m;
        let enabled = conn && self.can_command() || self.b3.sp.firing.is_some();
        let (label, tip) = (self.tx.t("lf.fire"), self.tx.t("lf.fireTip"));
        if self.hold_button(ui, Fire::Laser, "laser", &label, &tip, enabled) {
            let p = pf_or(&self.b3.sp.lf_power, 1.0);
            let max_ms = fire_max_ms(&self.b3.sp.lf_max);
            let s = laserfire::test_s(p, self.max_spindle());
            let lines = laserfire::fire_lines(s, self.grbl());
            if self.b3.sp.firing.is_none() && self.link.connected() && self.can_command() {
                self.log(self.tx.tv("lf.firing", &[("p", js_num(p)), ("s", js_num(s))]));
            }
            self.start_fire(Fire::Laser, lines, max_ms, None);
        }
        ui.add(egui::Label::new(RichText::new(self.tx.t("lf.safety")).font(theme::font(9.4, W::Regular)).color(WARNING)).wrap());
        rpsect::rule(ui);
    }

    fn torch_block(&mut self, ui: &mut egui::Ui, conn: bool) {
        self.thc_block(ui);
        let w = ui.available_width();
        let mut p = std::mem::take(&mut self.b3.sp.pilot);
        let (l, t) = (self.tx.t("pl.pilotTime"), self.tx.t("pl.pilotTimeTip"));
        if self.row_field(ui, &l, &t, &mut p) {
            p = js_num(pilot_sec(&p));
            self.sp_save(KEY_PILOT, p.clone());
        }
        self.b3.sp.pilot = p;
        let enabled = conn && self.can_command();
        let pilot_label = match self.b3.sp.firing.as_ref().filter(|f| f.what == Fire::Pilot) {
            Some(f) => format!("{} {:.1} s", self.tx.t("pl.pilot"), ((f.max_ms - f.t0.elapsed().as_secs_f64() * 1000.0) / 1000.0).max(0.0)),
            None => self.tx.t("pl.pilot"),
        };
        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("sparkle"), &pilot_label, enabled && self.b3.sp.firing.is_none())
            .on_hover_text(self.tx.t("pl.pilotTip"))
            .clicked()
        {
            if self.b3.sp.torch_confirmed {
                self.pilot_go();
            } else {
                self.b3.sp.torch_ask = Some(("pl.pilotConfirm", true));
            }
        }
        let (label, tip) = (self.tx.t("pl.fire"), self.tx.t("pl.fireTip"));
        if self.hold_button(ui, Fire::Torch, "bolt", &label, &tip, enabled || self.b3.sp.firing.is_some()) {
            if self.b3.sp.torch_confirmed {
                self.start_fire(Fire::Torch, vec!["M3 S1000".into()], TORCH_MAX_MS, None);
            } else {
                // erst bestätigen – danach erneut drücken und halten
                self.b3.sp.torch_ask = Some(("pl.fireConfirm", false));
            }
        }
        rpsect::rule(ui);
    }

    fn pilot_go(&mut self) {
        let sec = pilot_sec(&self.b3.sp.pilot);
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        self.log(self.tx.tv("pl.pilotRun", &[("s", js_num(sec))]));
        let done = self.tx.t("pl.pilotDone");
        self.start_fire(Fire::Pilot, vec!["M3 S1000".into()], sec * 1000.0, Some(done));
    }

    fn torch_dialog(&mut self, ctx: &egui::Context) {
        let Some((key, pilot)) = self.b3.sp.torch_ask else { return };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("torch-ask")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.add(egui::Label::new(crate::texts::plain(&self.tx.t(key))).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button(RichText::new(self.tx.t("dlg.cancel")).strong()).clicked() {
                    answer = Some(false);
                }
                if ui.button(RichText::new(self.tx.t("nat.yes")).color(DANGER)).clicked() {
                    answer = Some(true);
                }
            });
        });
        match answer {
            Some(false) => self.b3.sp.torch_ask = None,
            Some(true) => {
                self.b3.sp.torch_ask = None;
                self.b3.sp.torch_confirmed = true;
                if pilot {
                    self.pilot_go();
                } else {
                    self.log(self.tx.t("pl.fireArmed"));
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::texts::{Texts, LANGS};

    #[test]
    fn fields_like_the_window() {
        assert_eq!(parse_float("12.5abc"), 12.5);
        assert_eq!(parse_float("  -3e2x"), -300.0);
        assert!(parse_float("abc").is_nan());
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(pf_or("0", 7.0), 7.0);
        assert_eq!(clean_power("0.01"), 0.1);
        assert_eq!(clean_power("250"), 100.0);
        assert_eq!(clean_power("x"), 1.0);
        assert_eq!(clean_max("2.6"), 3.0);
        assert_eq!(clean_max("99"), 30.0);
        assert_eq!(clean_max("0"), 5.0);
        assert_eq!(fire_max_ms("2.5"), 2500.0);
        assert_eq!(pilot_sec("5"), 2.0);
        assert_eq!(pilot_sec("0.1"), 0.2);
    }

    /// Zeilen wie im Fenster der App (spindlew.rs: spindleCode + " S" + rpm, M8 dazu; M9 vor M5)
    #[test]
    fn spindle_lines_like_the_app() {
        assert_eq!(on_lines("M3", 12000.0, false, false), ["M3 S12000"]);
        assert_eq!(on_lines("M3", 12000.0, true, false), ["M4 S12000"]);
        assert_eq!(on_lines("M4", 500.0, false, true), ["M4 S500", "M8"]);
        assert_eq!(off_lines(false), ["M5"]);
        assert_eq!(off_lines(true), ["M9", "M5"]);
        // Testschuss: S und Zeilen aus core/src/laserfire.rs (eingebunden)
        assert_eq!(laserfire::fire_lines(laserfire::test_s(1.0, 1000.0), true), ["G1 F100", "M3 S10"]);
        assert_eq!(laserfire::fire_lines(laserfire::test_s(1.0, 1000.0), false), ["M3 S10"]);
    }

    fn check() -> FireCheck {
        FireCheck { held: true, focused: Some(true), minimized: Some(false), connected: true, job: false, elapsed_ms: 100.0, max_ms: 5000.0 }
    }

    /// Halten heißt halten: jeder Grund beendet den Schuss
    #[test]
    fn fire_ends_on_every_reason() {
        assert_eq!(fire_stop(&check()), None);
        assert_eq!(fire_stop(&FireCheck { held: false, ..check() }), Some("release"));
        assert_eq!(fire_stop(&FireCheck { focused: Some(false), ..check() }), Some("focus"));
        assert_eq!(fire_stop(&FireCheck { minimized: Some(true), ..check() }), Some("hidden"));
        assert_eq!(fire_stop(&FireCheck { connected: false, ..check() }), Some("conn"));
        assert_eq!(fire_stop(&FireCheck { job: true, ..check() }), Some("job"));
        assert_eq!(fire_stop(&FireCheck { elapsed_ms: 5000.0, ..check() }), Some("timeout"));
        // unbekannter Fokus beendet nichts
        assert_eq!(fire_stop(&FireCheck { focused: None, minimized: None, ..check() }), None);
    }

    fn board() -> (Link, Board) {
        let (b, r, w) = Board::start([0.0; 3], [0.0; 3], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(r, w);
        (link, b)
    }
    fn sent(b: &Board) -> Vec<String> {
        std::thread::sleep(Duration::from_millis(150));
        b.lines().into_iter().filter(|x| !x.starts_with('<')).collect()
    }

    /// Schuss über die echte Verbindung zum Schein-Board: Zeilen beim Drücken, M5 beim Loslassen
    #[test]
    fn fire_ends_with_m5_on_release() {
        let (link, b) = board();
        let mut sp = SpUi::default();
        let lines = laserfire::fire_lines(laserfire::test_s(2.0, 1000.0), true);
        sp.fire_begin(&link, Fire::Laser, &lines, 5000.0, None).unwrap();
        assert_eq!(sp.fire_tick(&link, true, Some(true), Some(false)), None);
        assert_eq!(sp.fire_tick(&link, false, Some(true), Some(false)).map(|x| x.0), Some("release"));
        assert!(sp.firing.is_none());
        // vorbei: nichts mehr
        assert_eq!(sp.fire_tick(&link, false, Some(true), Some(false)), None);
        assert_eq!(sent(&b), ["G1 F100", "M3 S20", "M5"]);
    }

    /// Fokus weg (oder Fenster verkleinert) schaltet aus, auch wenn die Maus noch gedrückt ist
    #[test]
    fn focus_loss_turns_the_laser_off() {
        let (link, b) = board();
        let mut sp = SpUi::default();
        sp.fire_begin(&link, Fire::Laser, &["M3 S10".to_string()], 5000.0, None).unwrap();
        assert_eq!(sp.fire_tick(&link, true, Some(false), Some(false)).map(|x| x.0), Some("focus"));
        sp.fire_begin(&link, Fire::Torch, &["M3 S1000".to_string()], TORCH_MAX_MS, None).unwrap();
        assert_eq!(sp.fire_tick(&link, true, Some(true), Some(true)).map(|x| x.0), Some("hidden"));
        assert_eq!(sent(&b), ["M3 S10", "M5", "M3 S1000", "M5"]);
    }

    /// Zeitgrenze: nach der Zeit aus (Meldung), und hängt das Fenster, schickt der Faden M5 – aber nur einmal
    #[test]
    fn time_limit_and_guard_thread() {
        let (link, b) = board();
        let mut sp = SpUi::default();
        sp.fire_begin(&link, Fire::Pilot, &["M3 S1000".to_string()], 50.0, Some("done".into())).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        // Pilot: kein Halten nötig, Zeit um → Ende mit eigener Meldung
        assert_eq!(sp.fire_tick(&link, false, Some(true), None), Some(("timeout", Some("done".to_string()), 50.0)));
        // nächster Schuss, das Fenster „hängt“ (kein fire_tick): der Faden schickt M5 nach Zeitgrenze + 250 ms
        sp.fire_begin(&link, Fire::Laser, &["M3 S5".to_string()], 100.0, None).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(sp.guard.load(Ordering::SeqCst), 0);
        assert_eq!(sent(&b), ["M3 S1000", "M5", "M3 S5", "M5"]);
        // danach beendet das Fenster den Schuss: noch ein M5 (schadet nie), der Faden schickt keins mehr
        assert!(sp.fire_end(&link));
        assert_eq!(sent(&b), ["M3 S1000", "M5", "M3 S5", "M5", "M5"]);
    }

    /// ohne Verbindung endet der Schuss sofort
    #[test]
    fn disconnect_ends_fire() {
        let (mut link, _b) = board();
        let mut sp = SpUi::default();
        sp.fire_begin(&link, Fire::Laser, &["M3 S5".to_string()], 5000.0, None).unwrap();
        link.close();
        assert_eq!(sp.fire_tick(&link, true, Some(true), None).map(|x| x.0), Some("conn"));
    }

    #[test]
    fn spindle_texts_exist_in_every_language() {
        let keys = [
            "sp.titleMill", "sp.titleLaser", "sp.titlePlasma", "sp.runCw", "sp.runCcw", "sp.max", "sp.rpm", "sp.rpmTip", "sp.cw", "sp.cwTip", "sp.ccw",
            "sp.ccwTip", "sp.invert", "sp.invertTip", "sp.invertOn", "sp.invertOff", "sp.m8", "sp.m8Tip", "sp.m8On", "sp.m8Off", "sp.wait", "sp.waitTip",
            "sp.waitSet", "sp.on", "sp.onTip", "sp.off", "sp.offBtn", "sp.offTip", "sp.jobRunning", "sp.stopInHold", "sp.resumeInHold", "sp.noRpm",
            "sp.clamped", "lf.power", "lf.powerTip", "lf.max", "lf.maxTip", "lf.fire", "lf.fireTip", "lf.safety", "lf.firing", "lf.timeout",
            "pl.pilotTime", "pl.pilotTimeTip", "pl.pilot", "pl.pilotTip", "pl.fire", "pl.fireTip", "pl.fireConfirm", "pl.pilotConfirm", "pl.fireArmed",
            "pl.pilotRun", "pl.pilotDone", "m.unlockFirst", "m.jogNotIdle", "nat.yes",
        ];
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in keys {
                assert!(tx.has(k), "{lang}: {k}");
            }
        }
    }
}
