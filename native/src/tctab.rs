//! WERKZEUGWECHSEL – Fenster und Einstellungen (src-ui/tcdlgw.rs, src-wasm/tcfloat.rs und toolChange.ts der App).
//! Den Ablauf selbst fährt tcio.rs im eigenen Faden; hier: das schwebende Fenster mit den Knöpfen je Schritt, die
//! Rückfragen, der sofortige Abbruch (tcAbort) bei Stopp, Alarm, Reset, Trennen und Job-Ende, und der Abschnitt
//! „Werkzeugwechsel (M6 / M0)“ unter Maschine → Werkzeug.
//! Werkzeugmagazin mit fester Reihe (M64/M65, nur grblHAL/FluidNC): bei M6 legt tcmag.rs ab und holt, sonst von Hand.
//! Nicht an einer echten Maschine ausprobiert.
use crate::rpsect;
use crate::jsmath::{js_num, to_fixed};
use crate::probeio::Pio;
use crate::settings::Settings;
use crate::tcio::{self, Flow, Shared};
use crate::texts::{plain, Texts};
use crate::theme::{self, MUTED, WARNING};
use crate::App;
use eframe::egui::{self, RichText};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

/// offene Rückfrage im Fenster
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ask {
    Skip,
    Stop,
    ManualResume,
    Reference,
}

pub struct TcUi {
    pub sh: Arc<Shared>,
    pub(crate) h: Option<JoinHandle<()>>,
    tx: Sender<String>,
    rx: Receiver<String>,
    ask: Option<Ask>,
    /// zuletzt gesehen: Alarm, verbunden, Job läuft, Neustarts der Steuerung
    seen: (Option<i64>, bool, bool, u64),
    /// „Referenz messen“ hat das Antast-Kennzeichen gesetzt (Stopp = Halt, Jog-Abbruch, Reset)
    probing: bool,
    bufs: std::collections::HashMap<String, String>,
    /// Werkzeugmagazin (Stand + Speichern), neu gelesen, solange kein Ablauf läuft
    pub mag: Option<Arc<crate::tcmag::MagIo>>,
    /// Fenster „Werkzeugmagazin“ offen
    pub mag_open: bool,
    pub mag_bufs: std::collections::HashMap<String, String>,
    /// bestätigter Spindel-Inhalt „Verbindung|Platz“ (spindleKnown)
    pub mag_sure: Option<String>,
    /// offene Frage vor Holen/Ablegen
    pub mag_ask: Option<crate::magwin::SureAsk>,
    /// Holen/Ablegen aus dem Fenster läuft: danach gilt der Inhalt als bestätigt
    pub mag_after_known: bool,
    /// der Job hielt im Hintergrund an einem Werkzeugwechsel (slots.rs): beginnt erst nach einem Klick
    held: bool,
}

impl Default for TcUi {
    fn default() -> Self {
        let (tx, rx) = channel();
        TcUi { sh: Arc::new(Shared::default()), h: None, tx, rx, ask: None, seen: (None, false, false, 0), probing: false, bufs: Default::default(), mag: None, mag_open: false, mag_bufs: Default::default(), mag_sure: None, mag_ask: None, mag_after_known: false, held: false }
    }
}

impl TcUi {
    /// toolChangeBusy
    pub fn busy(&self) -> bool {
        self.held || self.running()
    }
    /// fährt, misst oder fragt gerade etwas (ein zurückgehaltener Wechsel noch nicht)
    pub fn running(&self) -> bool {
        self.sh.lock().busy() || self.h.as_ref().is_some_and(|h| !h.is_finished())
    }
}

/// Würde dieser Halt von selbst etwas fahren oder weitermachen? (M6, M0 mit Werkzeug, Nachmessen) – ein gewöhnliches M0 nicht
pub fn needs_hold(note: &str, m6: bool) -> bool {
    m6 || tcio::is_drift_note(note) || tcio::parse_tool_note(note).is_some()
}

fn small(ui: &mut egui::Ui, text: String, color: egui::Color32) {
    ui.add(egui::Label::new(RichText::new(text).font(theme::font(9.6, theme::W::Regular)).color(color)).wrap());
}

impl App {
    /// Diese Maschine wurde gerade ausgewählt (slots.rs): nachholen, was im Hintergrund geschah, OHNE etwas zu schicken.
    /// Job inzwischen zu Ende oder Steuerung neu gestartet: Hinweis zu, Referenzen gelten nicht mehr. Wartet ein
    /// Werkzeugwechsel, wird er zurückgehalten – vom Auswählen fährt nie etwas los
    pub(crate) fn tc_selected(&mut self) {
        let alarm = self.link.alarm.or_else(|| self.link.state.starts_with("Alarm").then_some(-1));
        let job = self.link.has_job() || self.link.job.is_some();
        let now = (alarm, self.link.connected(), job, self.link.watch.flushes());
        let was = std::mem::replace(&mut self.tc.seen, now);
        if !job || alarm.is_some() || !now.1 || was.3 != now.3 {
            self.tc_forget_refs();
            self.tc.sh.set_state("idle", "");
        }
        self.tc.ask = None;
        self.tc.held = self.link.tool_change.as_ref().is_some_and(|(note, _, m6)| needs_hold(note, *m6));
    }

    /// Fenster „Werkzeugwechsel wartet“ (nur nach dem Auswählen einer Maschine, die im Hintergrund angehalten hat)
    fn tc_held_window(&mut self, ctx: &egui::Context) {
        if !self.tc.held {
            return;
        }
        let Some((note, ..)) = self.link.tool_change.clone() else { return };
        let mut go = false;
        crate::theme::window(self.tx.t("tc.title"))
            .id(egui::Id::unique("nat-tc-held"))
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0))
            .show(ctx, |ui| {
                ui.add(egui::Label::new(self.tx.tv("nat.slots.toolHeld", &[("note", note)])).wrap());
                ui.add_space(6.0);
                go = ui.button(self.tx.t("nat.slots.toolGo")).clicked();
            });
        if go {
            self.tc.held = false; // tc_tick beginnt ihn im nächsten Bild wie sonst auch
        }
    }

    /// Ablauf für einen neuen Faden: Verbindung, Antast-Einstellungen, Umrichter-Einstellung
    pub(crate) fn tc_flow(&mut self, ctx: &egui::Context) -> Option<Flow> {
        let m = self.link.handle()?;
        self.probe.load();
        let (tx, c) = (self.tc.tx.clone(), ctx.clone());
        let io = Pio::new(m, self.link.watch.clone(), self.link.stop_counter(), Texts::new(&self.tx.lang), Box::new(move |s| {
            let _ = tx.send(s);
            c.request_repaint();
        }));
        let c = ctx.clone();
        let spin = crate::spindlestart::stored(Settings::load().get(crate::spindlestart::KEY).as_deref());
        let mag = Some(self.mag_now());
        Some(Flow { io, sh: self.tc.sh.clone(), s: self.probe.set.clone(), spin, wake: Box::new(move || c.request_repaint()), mag })
    }

    /// Magazin für Fenster und Ablauf; ohne laufenden Ablauf frisch aus dem Speicher (Firmware von jetzt)
    pub fn mag_now(&mut self) -> Arc<crate::tcmag::MagIo> {
        let running = self.tc.h.as_ref().is_some_and(|h| !h.is_finished());
        if let (true, Some(m)) = (running, self.tc.mag.as_ref()) {
            return m.clone();
        }
        let fw = self.link.firmware.as_deref().and_then(|f| f.split_whitespace().next()).unwrap_or("").to_string();
        let ok = self.link.is_grbl() && (fw == "grblHAL" || fw == "FluidNC");
        let m = crate::tcmag::load(&Settings::load());
        let io = Arc::new(crate::tcmag::MagIo::new(m, ok, Box::new(|m| {
            let _ = crate::tcmag::save(m);
        })));
        self.tc.mag = Some(io.clone());
        io
    }

    /// atcEnv der App: verbunden mit GRBL-Familie, Firmware, referenziert, mm, fester Sensor
    pub fn rack_env(&mut self) -> crate::magazine::RackEnv {
        self.probe.load();
        let fw = self.link.firmware.as_deref().and_then(|f| f.split_whitespace().next()).unwrap_or("").to_string();
        let homed = crate::placeswin::homed(&self.link.settings, self.link.home_state());
        let inches = self.link.settings.get("$13").is_some_and(|s| !s.trim().is_empty() && crate::importdxf::parse_float(s.trim()) == 1.0);
        let s = &self.probe.set;
        crate::tcmag::rack_env(self.link.connected() && self.link.is_grbl(), &fw, homed, inches, s.get("tcMode"), s.get("sensorSet"))
    }

    fn grbl_now(&self) -> bool {
        self.link.is_grbl() && crate::run::grbl_family(self.link.firmware.as_deref(), self.link.last_status.is_some())
    }

    fn job_is_lathe(&self) -> bool {
        self.runner.job.as_ref().is_some_and(|j| j.mode == "lathe")
    }

    /// Sofort abbrechen (tcAbort): Fahrt stoppen, kein Fortsetzen; stop_job = den angehaltenen Job auch beenden
    pub fn tc_abort(&mut self, reason: &str, stop_job: bool) {
        let atc = matches!(self.tc.sh.lock().state.as_str(), "atc" | "atcStep");
        if !self.tc.sh.abort(reason) {
            return;
        }
        // mitten im Magazin-Wechsel: Spannzange evtl. offen, Spindel-Inhalt unbekannt
        if atc {
            self.log(self.tx.t("mag.log.check"));
        }
        self.tc.ask = None;
        // abortProbe: Jog-Abbruch (im Job erledigt das der Stopp)
        if self.link.connected() && !self.link.has_job() {
            let _ = self.link.jog_cancel();
        }
        self.link.watch.with_guard(|g| {
            g.on = false;
            g.probing = false;
            g.own = false;
        });
        self.log(self.tx.tv("tc.log.aborted", &[("why", reason.to_string())]));
        if stop_job && self.link.connected() && self.link.has_job() {
            if let Err(e) = self.link.stop() {
                self.log(format!("{} {e}", self.tx.t("log.error")));
            }
        }
    }

    /// Stopp in der Job-Leiste (stopStreaming): läuft gerade ein Werkzeugwechsel, ihn zuerst beenden
    pub fn tc_on_stop(&mut self) {
        if self.link.has_job() || self.tc.sh.lock().ref_busy {
            let r = self.tx.t("tc.why.user");
            self.tc_abort(&r, false);
        }
    }

    /// Pause/Weiter in der Job-Leiste: während eines Werkzeugwechsels nur über dessen Fenster
    pub fn tc_blocks_pause(&mut self) -> bool {
        if self.tc.busy() {
            self.log(self.tx.t("tc.useDialog"));
            return true;
        }
        false
    }

    /// Jedes Bild (nach machine_poll): Meldungen, Werkzeugwechsel des Jobs, Abbrüche, Fenster
    pub fn tc_poll(&mut self, ctx: &egui::Context) {
        self.tc_tick(ctx);
        self.tc_held_window(ctx);
        self.tc_window(ctx);
        self.mag_window(ctx);
    }

    /// Der Ablauf allein, ohne Fenster – läuft auch mit verdecktem Fenster weiter (hidden.rs)
    pub(crate) fn tc_tick(&mut self, ctx: &egui::Context) {
        let lines: Vec<String> = self.tc.rx.try_iter().collect();
        for l in lines {
            self.log(l);
        }
        if self.tc.h.as_ref().is_some_and(|h| h.is_finished()) {
            let _ = self.tc.h.take().map(|h| h.join());
            if self.tc.probing {
                self.tc.probing = false;
                self.link.probing.store(false, Ordering::SeqCst);
            }
        }
        // Ereignisse der Steuerung (initToolChange)
        let alarm = self.link.alarm.or_else(|| self.link.state.starts_with("Alarm").then_some(-1));
        let conn = self.link.connected();
        let job = self.link.has_job() || self.link.job.is_some();
        let flushes = self.link.watch.flushes();
        let (a0, c0, j0, f0) = self.tc.seen;
        self.tc.seen = (alarm, conn, job, flushes);
        if alarm.is_some() && a0.is_none() {
            self.tc_forget_refs();
            let code = alarm.filter(|c| *c >= 0).map(|c| c.to_string()).unwrap_or_default();
            let r = self.tx.tv("tc.why.alarm", &[("code", code)]);
            self.tc_abort(&r, true);
        }
        if c0 && !conn {
            self.tc_forget_refs();
            let r = self.tx.t("tc.why.lost");
            self.tc_abort(&r, false);
        }
        if conn && flushes != f0 && c0 {
            self.tc_forget_refs();
            let r = self.tx.t("tc.why.reset");
            self.tc_abort(&r, false);
        }
        if j0 && !job {
            self.tc_forget_refs();
            let manual = self.tc.sh.lock().state == "manual";
            if manual {
                self.tc.sh.set_state("idle", "");
            } else {
                let r = self.tx.t("tc.why.stopped");
                self.tc_abort(&r, false);
            }
        }
        // von Hand weiter über einen anderen Weg (Job läuft wieder): Hinweis zu
        if self.tc.sh.lock().state == "manual" && self.link.job.as_ref().is_some_and(|j| !j.paused) && self.link.tool_change.is_none() {
            self.tc.sh.set_state("idle", "");
        }
        let req = self.tc.sh.lock().abort_req.take();
        if let Some((why, stop)) = req {
            self.tc_abort(&why, stop);
        }
        if self.link.tool_change.is_none() {
            self.tc.held = false; // Job gestoppt oder getrennt
        }
        if self.tc.held {
            return;
        }
        if let Some((note, tool, m6)) = self.link.tool_change.take() {
            self.tc_job_toolchange(&note, tool, m6, ctx);
        }
    }

    fn tc_forget_refs(&mut self) {
        let mut g = self.tc.sh.lock();
        g.ref_z = None;
        g.drift_ref = None;
    }

    /// Werkzeugwechsel vom Job (tcf_job_toolchange)
    fn tc_job_toolchange(&mut self, note: &str, tool: Option<u32>, m6: bool, ctx: &egui::Context) {
        if !m6 && tcio::is_drift_note(note) {
            self.tc_drift_point(ctx);
            return;
        }
        self.tc.sh.lock().kind = "change".into();
        // M0 ohne Werkzeugwechsel-Kommentar = gewöhnliche Pause (Fortsetzen-Knopf)
        if !m6 && tcio::parse_tool_note(note).is_none() {
            return;
        }
        if self.tc.busy() {
            return;
        }
        let st = Settings::load();
        let tools = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now();
        {
            let mut g = self.tc.sh.lock();
            g.tool = tcio::tool_info(note, tool, &tools);
            g.note = note.to_string();
            g.delta = None;
            g.z_set = None;
            g.spindle.clear();
            g.manual_start = None;
            g.msg.clear();
            g.no_top_logged = false;
        }
        // Drehbank: keine Fahrten von selbst – nur der Hinweis, weiter nach dem Klick
        if self.job_is_lathe() {
            self.tc.sh.set_state("manual", "");
            return;
        }
        // automatisches Magazin: nur wenn alles stimmt, sonst wie bisher von Hand (mit dem Grund im Protokoll)
        let mag = self.mag_now();
        let m = mag.get();
        let rack = m.kind == "rack";
        if rack && m6 {
            let id = tool.and_then(|n| (n as usize).checked_sub(1)).and_then(|i| tools.get(i)).and_then(|t| t["id"].as_str()).unwrap_or("").to_string();
            let slot = crate::magazine::slot_for_tool(&m, &id).cloned();
            if let Some(sl) = slot.as_ref().filter(|sl| sl.n == m.in_spindle) {
                self.log(self.tx.tv("mag.log.same", &[("n", js_num(sl.n))]));
                if let Err(e) = self.link.resume() {
                    self.log(format!("{} {e}", self.tx.t("log.error")));
                }
                return;
            }
            let env = self.rack_env();
            let b = crate::magazine::rack_blocked(&m, &env);
            if let (Some(sl), true) = (slot.clone(), b.why.is_empty()) {
                if let Some(f) = self.tc_flow(ctx) {
                    self.tc.h = Some(tcio::spawn(f, move |f| f.run("sensor", None, Some(sl))));
                    return;
                }
            }
            let reason = if !b.why.is_empty() {
                crate::tcmag::why_text(&self.tx, &b)
            } else {
                let label = tcio::tool_label(&self.tc.sh.lock().tool);
                self.tx.tv("mag.noSlotFor", &[("tool", label)])
            };
            self.log(self.tx.tv("mag.log.byHand", &[("why", reason)]));
            mag.set_in_spindle(-1.0); // von Hand gewechselt: danach sagt der Nutzer, was drin ist
        } else if rack {
            mag.set_in_spindle(-1.0);
        }
        self.probe.load();
        let mode = self.probe.set.get("tcMode");
        let grbl = self.grbl_now();
        let auto = grbl && (mode == 1.0 || mode == 2.0);
        if !auto {
            if grbl && self.probe.set.get("tcLift") != 2.0 {
                if let Some(f) = self.tc_flow(ctx) {
                    self.tc.h = Some(tcio::manual_lift(f));
                    return;
                }
            }
            self.tc.sh.set_state("manual", "");
            return;
        }
        let mode = if mode == 1.0 { "sensor" } else { "plate" };
        if let Some(f) = self.tc_flow(ctx) {
            self.tc.h = Some(tcio::spawn(f, move |f| f.run(mode, None, None)));
        }
    }

    /// Mess-Punkt „Werkzeug nachmessen“ erreicht: messen (wenn fällig) oder gleich weiter (on_drift_point)
    fn tc_drift_point(&mut self, ctx: &egui::Context) {
        if self.tc.busy() {
            return;
        }
        let resume = |app: &mut App| {
            if let Err(e) = app.link.resume() {
                app.log(format!("{} {e}", app.tx.t("log.error")));
            }
        };
        if !self.grbl_now() {
            self.log(self.tx.t("dr.log.grblOnly"));
            resume(self);
            return;
        }
        self.probe.load();
        let s = &self.probe.set;
        let sensor = s.get("tcMode") == 1.0;
        let on = |v: f64| v != 0.0 && !v.is_nan();
        if !sensor && !on(s.get("tcPos")) {
            self.log(self.tx.t("dr.log.noSpot"));
            resume(self);
            return;
        }
        if sensor && !on(s.get("sensorSet")) {
            self.log(self.tx.t("pr.sensorNotSet"));
            resume(self);
            return;
        }
        // noch nicht fällig, wenn eine Referenz da ist (Laufzeit-Schätzung im G-Code war zu kurz)
        let dr_min = s.get("drMin");
        {
            let g = self.tc.sh.lock();
            let rf = if sensor { g.ref_z } else { g.drift_ref };
            let young = g.drift_at.is_some_and(|t| (t.elapsed().as_millis() as f64) < dr_min * 30_000.0);
            if rf.is_some() && young {
                drop(g);
                resume(self);
                return;
            }
        }
        {
            let mut g = self.tc.sh.lock();
            g.kind = "drift".into();
            g.tool = tcio::Tool::default();
            g.note.clear();
            g.delta = None;
            g.z_set = None;
            g.spindle.clear();
            g.no_top_logged = false;
        }
        if let Some(f) = self.tc_flow(ctx) {
            self.tc.h = Some(tcio::spawn(f, move |f| f.run_drift(sensor)));
        }
    }

    /// „Referenz messen“ (ohne Job): Prüfungen wie tcf_measure_reference, dann die Rückfrage
    fn tc_reference_click(&mut self) {
        if !self.link.connected() {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        }
        if !self.grbl_now() {
            self.log(self.tx.t("pr.grblOnly"));
            return;
        }
        if self.tc.busy() || self.link.has_job() || self.link.job.is_some() || self.probe.busy() || self.runner.busy() {
            self.log(self.tx.t("sp.jobRunning"));
            return;
        }
        let st = self.link.watch.snap().state;
        if st != "Idle" {
            self.log(self.tx.tv("m.jogNotIdle", &[("s", st)]));
            return;
        }
        let s = &self.probe.set;
        if s.get("sensorSet") == 0.0 || s.get("sensorSet").is_nan() {
            self.log(self.tx.t("pr.sensorNotSet"));
            return;
        }
        self.tc.ask = Some(Ask::Reference);
    }

    /// Antwort auf eine Rückfrage
    fn tc_ask_yes(&mut self, a: Ask, ctx: &egui::Context) {
        match a {
            Ask::Skip => self.tc.sh.answer("skip"),
            Ask::Stop => {
                let r = self.tx.t("tc.why.user");
                self.tc_abort(&r, true);
            }
            Ask::ManualResume => self.tc_manual_resume(ctx),
            Ask::Reference => {
                // seit der Frage nichts geändert? (kein Job, steht, nichts läuft)
                if self.tc.busy() || self.link.has_job() || self.probe.busy() || self.link.watch.snap().state != "Idle" {
                    self.log(self.tx.t("sp.jobRunning"));
                    return;
                }
                if let Some(f) = self.tc_flow(ctx) {
                    self.link.probing.store(true, Ordering::SeqCst);
                    self.tc.probing = true;
                    self.tc.h = Some(tcio::measure_reference(f));
                }
            }
        }
    }

    /// Von Hand: Weiter (tcf_manual_resume)
    fn tc_manual_resume(&mut self, ctx: &egui::Context) {
        if self.tc.sh.lock().state != "manual" || self.tc_hand_moving() {
            return;
        }
        let st = self.tc.sh.lock().manual_start.take();
        if let (Some(st), true) = (st, self.grbl_now()) {
            if let Some(f) = self.tc_flow(ctx) {
                self.tc.h = Some(tcio::manual_resume(f, st));
                return;
            }
        }
        self.tc.sh.set_state("idle", "");
        if let Err(e) = self.link.resume() {
            self.log(format!("{} {e}", self.tx.t("log.error")));
        }
    }

    /// In der Pause von Hand gefahren und noch nicht angekommen: erst dann weiter (sagt es in der Konsole)
    fn tc_hand_moving(&mut self) -> bool {
        let moving = self.link.hand_moving();
        if moving {
            let s = self.state_text();
            self.log(self.tx.tv("m.jogNotIdle", &[("s", s)]));
        }
        moving
    }

    /// Von Hand: doch mit der Tastplatte messen (tcf_manual_plate)
    fn tc_manual_plate(&mut self, ctx: &egui::Context) {
        if self.tc.sh.lock().state != "manual" || !self.grbl_now() || self.job_is_lathe() || self.tc.h.is_some() || self.tc_hand_moving() {
            return;
        }
        let st = self.tc.sh.lock().manual_start.take();
        if let Some(f) = self.tc_flow(ctx) {
            self.tc.h = Some(tcio::spawn(f, move |f| f.run("plate", st, None)));
        }
    }

    /// das schwebende Fenster (tc_float): Titel, Werkzeug, Schritt, Meldung, Ergebnis, Taster live, Knöpfe
    fn tc_window(&mut self, ctx: &egui::Context) {
        let (state, kind, msg, tool, delta, z_set, spindle, pending) = {
            let g = self.tc.sh.lock();
            (g.state.clone(), g.kind.clone(), g.msg.clone(), g.tool.clone(), g.delta, g.z_set, g.spindle.clone(), g.pending)
        };
        if state == "idle" {
            self.tc.ask = self.tc.ask.filter(|a| *a == Ask::Reference);
        } else {
            let drift = kind == "drift";
            let k = |key: &str| -> String {
                match key.strip_prefix("tc.") {
                    Some(rest) if drift => format!("dr.{rest}"),
                    _ => key.to_string(),
                }
            };
            let s = &self.probe.set;
            let pos = s.get("tcPos") != 0.0 && !s.get("tcPos").is_nan();
            let params: Vec<(&str, String)> = vec![
                ("travel", js_num(s.get("tcTravel"))),
                ("plate", js_num(s.get("plate"))),
                ("x", if pos { js_num(s.get("tcX")) } else { "-".into() }),
                ("y", if pos { js_num(s.get("tcY")) } else { "-".into() }),
                ("d", delta.map_or("-".into(), |d| to_fixed(d, 3))),
                ("z", z_set.map_or("-".into(), |z| to_fixed(z, 2))),
                ("s", spindle.clone()),
            ];
            let tx = &self.tx;
            let title = tx.t(&k("tc.dlgTitle"));
            let tool_line = if drift { tx.tv("dr.sub", &[("m", js_num(s.get("drMin")))]) } else { tcio::tool_label(&tool) };
            let step = tx.tv(&k(&format!("tc.st.{state}")), &params);
            let grbl = self.grbl_now();
            let lathe = self.job_is_lathe();
            let contact = self.link.watch.snap().pins.contains('P');
            let mut click: Option<&'static str> = None;
            crate::theme::window(title)
                .id(egui::Id::unique("nat-tc-float"))
                .collapsible(false)
                .resizable(false)
                .default_width(380.0)
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0))
                .show(ctx, |ui| {
                    ui.label(RichText::new(tool_line).strong());
                    ui.label(plain(&step));
                    if state == "atcStep" {
                        ui.label(RichText::new(self.tc.sh.lock().step_text.clone()).strong());
                        small(ui, tx.t("mag.stepHint"), MUTED);
                    }
                    if !msg.is_empty() {
                        ui.label(RichText::new(format!("⚠ {msg}")).color(WARNING));
                    }
                    if state == "waitResume" {
                        if delta.is_some() {
                            ui.label(RichText::new(tx.tv(&k("tc.resDelta"), &params)).strong());
                        } else if z_set.is_some() {
                            ui.label(RichText::new(tx.tv("tc.resPlate", &params)).strong());
                        }
                        if !spindle.is_empty() {
                            small(ui, tx.tv("tc.resSpindle", &params), MUTED);
                        }
                    }
                    if matches!(state.as_str(), "waitPlate" | "waitSwap" | "failed") {
                        let (t, c) = if contact { (format!("● {}", tx.t("pr.liveOn")), theme::DANGER) } else { (format!("○ {}", tx.t("pr.liveOpen")), theme::SUCCESS) };
                        ui.label(RichText::new(t).color(c));
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let mut b = |ui: &mut egui::Ui, label: String, id: &'static str, on: bool| {
                            if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                                click = Some(id);
                            }
                        };
                        match state.as_str() {
                            "manual" => {
                                if grbl && !lathe {
                                    b(ui, format!("↓ {}", tx.t("tc.b.plateNow")), "plate", true);
                                }
                                b(ui, format!("✓ {}", tx.t("tc.b.resume")), "mresume", true);
                            }
                            "waitSwap" => {
                                b(ui, format!("↓ {}", tx.t("tc.b.measure")), "go", pending);
                                b(ui, tx.t(&k("tc.b.skip")), "skip", pending);
                            }
                            "waitPlate" => {
                                b(ui, format!("↓ {}", tx.t("tc.b.probe")), "go", pending);
                                b(ui, tx.t(&k("tc.b.skip")), "skip", pending);
                            }
                            "failed" => {
                                b(ui, format!("↻ {}", tx.t("tc.b.retry")), "go", pending);
                                b(ui, tx.t(&k("tc.b.skip")), "skip", pending);
                            }
                            "waitRemove" => b(ui, format!("✓ {}", tx.t("tc.b.removed")), "go", pending),
                            "waitResume" => b(ui, format!("✓ {}", tx.t("tc.b.resume")), "go", pending),
                            "atcStep" => b(ui, format!("→ {}", tx.t("mag.b.step")), "go", pending),
                            _ => {}
                        }
                        if state == "aborted" {
                            b(ui, tx.t("tc.b.close"), "close", true);
                        } else {
                            // bis auf „Abgebrochen“ hat jeder Schritt den Stopp-Knopf
                            let r = ui.add(egui::Button::new(RichText::new(format!("■ {}", tx.t("tc.b.stop"))).color(theme::DANGER)));
                            if r.clicked() {
                                click = Some("stop");
                            }
                        }
                    });
                });
            match click {
                Some("go") => self.tc.sh.answer("go"),
                Some("skip") => self.tc.ask = Some(Ask::Skip),
                Some("stop") => self.tc.ask = Some(Ask::Stop),
                Some("close") => {
                    if self.tc.sh.lock().state == "aborted" {
                        self.tc.sh.set_state("idle", "");
                    }
                }
                Some("plate") => self.tc_manual_plate(ctx),
                Some("mresume") => self.tc.ask = Some(Ask::ManualResume),
                _ => {}
            }
        }
        // Rückfragen (confirm der App)
        let Some(a) = self.tc.ask else { return };
        let drift = self.tc.sh.lock().kind == "drift";
        let q = match a {
            Ask::Skip => self.tx.t(if drift { "dr.skipConfirm" } else { "tc.skipConfirm" }),
            Ask::Stop => self.tx.t("tc.stopConfirm"),
            Ask::ManualResume => self.tx.t("tc.manualConfirm"),
            Ask::Reference => {
                let s = &self.probe.set;
                self.tx.tv("tc.refConfirm", &[("x", js_num(s.get("sx"))), ("y", js_num(s.get("sy")))])
            }
        };
        let go = match a {
            Ask::Skip => self.tx.t(if drift { "dr.b.skip" } else { "tc.b.skip" }),
            Ask::Stop => self.tx.t("tc.b.stop"),
            Ask::ManualResume => self.tx.t("tc.b.resume"),
            Ask::Reference => self.tx.t("tc.refGo"),
        };
        let (mut yes, mut no) = (false, false);
        crate::theme::window(self.tx.t("tc.dlgTitle"))
            .id(egui::Id::unique("nat-tc-ask"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(plain(&q));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    no = ui.button(self.tx.t("dlg.cancel")).clicked();
                    yes = ui.button(go.as_str()).clicked();
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            no = true;
        }
        if yes {
            self.tc.ask = None;
            self.tc_ask_yes(a, ctx);
        } else if no {
            self.tc.ask = None;
        }
    }

    /// Werkzeugmagazin an (rackOn: Art „rack“)? Dann der Stand für die Start-Prüfung (run.rs rack_refused)
    pub fn rack_on_now(&mut self) -> Option<crate::tcmag::RackGate> {
        let m = self.mag_now().get();
        if m.kind != "rack" {
            return None;
        }
        let env = self.rack_env();
        let st = Settings::load();
        let tools = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now();
        let ids = tools.iter().map(|t| (t["id"].as_str().unwrap_or("").to_string(), t["name"].as_str().unwrap_or("").to_string())).collect();
        let sure = self.mag_sure();
        Some(crate::tcmag::RackGate { blocked: crate::magazine::rack_blocked(&m, &env), m, ids, sure })
    }

    // ------------------------------------------------------------------ Einstellungen (tcSettings)

    fn tc_num(&mut self, ui: &mut egui::Ui, k: &str, label: &str, tip: &str) {
        let cur = js_num(self.probe.set.get(k));
        let id = egui::Id::unique(("tc-field", k));
        let mut commit = None;
        rpsect::plain_row(ui, &self.tx.t(label), &self.tx.t(tip), |ui| {
            let focused = ui.memory(|m| m.has_focus(id));
            let b = self.tc.bufs.entry(k.to_string()).or_default();
            if !focused {
                *b = cur.clone();
            }
            let r = ui.add(rpsect::field(b).id(id));
            if r.lost_focus() {
                commit = Some(b.clone());
            }
        });
        if let Some(raw) = commit {
            let v = crate::lathewin::parse_float(&raw);
            if v.is_finite() {
                let nv = match k {
                    "drMin" => ((v + 0.5).floor()).clamp(5.0, 600.0),
                    "tcWorkZ" => v.clamp(0.0, 500.0),
                    "tcTravel" => v.clamp(1.0, 300.0),
                    "tcFeed" => v.clamp(100.0, 10000.0),
                    _ => v,
                };
                self.probe.set.set(k, nv);
                self.probe_save();
            }
        }
    }

    fn tc_pick(&mut self, ui: &mut egui::Ui, k: &str, label: &str, tip: &str, opts: &[(f64, &str)]) {
        let cur = self.probe.set.get(k);
        let shown = opts.iter().find(|o| o.0 == cur).map(|o| self.tx.t(o.1)).unwrap_or_else(|| js_num(cur));
        let mut pick = None;
        rpsect::plain_row(ui, &self.tx.t(label), &self.tx.t(tip), |ui| {
            rpsect::combo(("tc-pick", k)).width(150.0).selected_text(rpsect::combo_text(shown)).show_ui(ui, |ui| {
                for (v, t) in opts {
                    if ui.selectable_label(cur == *v, self.tx.t(t)).clicked() {
                        pick = Some(*v);
                    }
                }
            });
        });
        if let Some(v) = pick {
            self.probe.set.set(k, v);
            self.probe_save();
        }
    }

    fn tc_check(&mut self, ui: &mut egui::Ui, k: &str, label: &str, tip: &str) {
        let mut on = self.probe.set.get(k) == 1.0;
        if rpsect::check(ui, &self.tx.t(label), &mut on, true).on_hover_text(self.tx.t(tip)).changed() {
            self.probe.set.set(k, if on { 1.0 } else { 0.0 });
            self.probe_save();
        }
    }

    /// Abschnitt „Werkzeugwechsel (M6 / M0)“ unter Maschine → Werkzeug (tcSettings der App, ohne Magazin-Knopf)
    pub fn tc_section(&mut self, ui: &mut egui::Ui) {
        rpsect::sub(ui, &self.tx.t("tc.title"));
        self.tc_pick(ui, "tcMode", "tc.mode", "tc.modeTip", &[(0.0, "tc.mode0"), (1.0, "tc.mode1"), (2.0, "tc.mode2")]);
        self.tc_pick(ui, "tcLift", "tc.lift", "tc.liftTip", &[(3.0, "tc.lift3"), (1.0, "tc.lift1"), (0.0, "tc.lift0"), (2.0, "tc.lift2")]);
        let (mode, lift) = (self.probe.set.get("tcMode"), self.probe.set.get("tcLift"));
        let dr_on = self.probe.set.get("drOn") == 1.0;
        if lift == 1.0 || lift == 3.0 {
            self.tc_num(ui, "tcWorkZ", "tc.workZ", "tc.workZTip");
        }
        if lift == 0.0 || (lift == 2.0 && mode != 0.0) {
            self.tc_num(ui, "tcSafe", "tc.safe", "tc.safeTip");
        }
        self.tc_num(ui, "tcFeed", "tc.feed", "tc.feedTip");
        if mode != 0.0 || dr_on {
            self.tc_num(ui, "tcTravel", "tc.travel", "tc.travelTip");
            if mode == 1.0 {
                self.tc_num(ui, "tcSz", "tc.sz", "tc.szTip");
            }
            self.tc_pick(ui, "tcPos", "tc.pos", "tc.posTip", &[(0.0, "tc.pos0"), (1.0, "tc.pos1")]);
            if self.probe.set.get("tcPos") == 1.0 {
                self.tc_num(ui, "tcX", "tc.x", "tc.xTip");
                self.tc_num(ui, "tcY", "tc.y", "tc.yTip");
                if rpsect::wide(ui, &mut self.icons, Some("pin"), &self.tx.t("tc.here"), true).on_hover_text(self.tx.t("tc.hereTip")).clicked() {
                    self.tc_here();
                }
            }
            let s = &self.probe.set;
            let reuse = if mode == 1.0 {
                self.tx.tv("tc.reuseSensor", &[("x", js_num(s.get("sx"))), ("y", js_num(s.get("sy"))), ("f", js_num(s.get("fast"))), ("sl", js_num(s.get("slow")))])
            } else {
                self.tx.tv("tc.reusePlate", &[("d", js_num(s.get("plate"))), ("f", js_num(s.get("fast"))), ("sl", js_num(s.get("slow")))])
            };
            small(ui, reuse, MUTED);
            if mode == 1.0 {
                let rf = self.tc.sh.lock().ref_z;
                small(ui, rf.map_or_else(|| self.tx.t("tc.refNone"), |z| self.tx.tv("tc.refSet", &[("z", to_fixed(z, 3))])), MUTED);
                let off = !self.link.connected() || !self.grbl_now() || self.link.has_job() || self.link.job.is_some() || self.tc.busy();
                if rpsect::wide(ui, &mut self.icons, None, &self.tx.t("tc.refGo"), !off).on_hover_text(self.tx.t("tc.refGoTip")).clicked() {
                    self.tc_reference_click();
                }
            }
        }
        self.tc_check(ui, "tcM6", "tc.m6", "tc.m6Tip");
        self.tc_check(ui, "drOn", "dr.on", "dr.onTip");
        if self.probe.set.get("drOn") == 1.0 {
            self.tc_num(ui, "drMin", "dr.min", "dr.minTip");
            let s = &self.probe.set;
            let how = if mode == 1.0 {
                self.tx.tv("dr.howSensor", &[("x", js_num(s.get("sx"))), ("y", js_num(s.get("sy")))])
            } else if s.get("tcPos") != 0.0 && !s.get("tcPos").is_nan() {
                self.tx.tv("dr.howPlate", &[("x", js_num(s.get("tcX"))), ("y", js_num(s.get("tcY")))])
            } else {
                self.tx.t("dr.howNoSpot")
            };
            small(ui, how, MUTED);
        }
        if rpsect::wide(ui, &mut self.icons, Some("wrench"), &self.tx.t("mag.openDlg"), true).on_hover_text(self.tx.t("mag.tip")).clicked() {
            self.mag_open();
        }
    }

    /// „Aktuelle Position als Wechselposition“
    fn tc_here(&mut self) {
        let Some(m) = self.link.mpos.filter(|_| self.link.connected()) else {
            self.log(self.tx.t("conn.connectFirst"));
            return;
        };
        let x = crate::lathewin::parse_float(&to_fixed(m[0], 3));
        let y = crate::lathewin::parse_float(&to_fixed(m[1], 3));
        self.probe.set.set("tcX", x);
        self.probe.set.set("tcY", y);
        self.probe_save();
        self.log(self.tx.tv("tc.hereDone", &[("x", js_num(x)), ("y", js_num(y))]));
    }
}
