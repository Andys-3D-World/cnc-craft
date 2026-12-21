//! GEDRÜCKT HALTEN ZUM FAHREN IM PROBESTÜCK – wie src-ui/hjog.rs (hj_press, hj_tick, drive) mit src/holdJog.ts
//! (endHold, stopDrive, sendCancel, holdRelease). Regeln und Rechnungen unverändert aus src-tauri/src/jogrules.rs
//! (hold_block, hold_action, should_retry_cancel, hold_velocity, ahead_ms, travel_box, jog_bed, plan_hold_step).
//!
//! Mit „Fahren, solange gedrückt“ (Haken unter den Pfeilen) fährt ein Pfeil-Knopf oder eine Pfeiltaste (jogkeys.rs),
//! solange er gehalten wird: alle 50 ms gehen kurze `$J=`-Schritte (0,1 s Weg) hinaus, höchstens 4 unterwegs und nur so
//! viele, wie die Maschine gleich abfährt. GRBL kennt kein „fahre, bis ich Stopp sage“.
//!
//! SICHERHEIT (.claude/skills/machine-safety) – NICHT an einer echten Maschine ausprobiert, nur gegen fakegrbl.rs:
//!  - Loslassen, Maus verlässt den Knopf, Fenster verliert den Fokus oder wird verkleinert, ein Dialog geht auf, ein
//!    Textfeld bekommt die Tasten, ein anderer Reiter, Haken aus, Trennen, Alarm, Job, Antasten/Werkzeugwechsel/Makro,
//!    jeder Stopp (Stopp-Zähler), ein Schritt mit Fehler oder ohne Antwort → sofort Jog-Abbruch (0x85), ohne Reset.
//!  - Danach muss neu gedrückt werden – eine unterbrochene Fahrt geht nie von selbst weiter (eine zweite Taste hält an,
//!    die erste zählt erst nach neuem Drücken; Tasten-Wiederholung startet nie).
//!  - 0x85 nur an die GRBL-Familie (hold_supported) und nur, wenn diese Fahrt selbst gefahren ist.
//!  - Bett und Verfahrweg ($130–$132, referenziert) begrenzen jeden Schritt, bevor er hinausgeht.
//!  - Hängt das Fenster, kommen keine neuen Schritte: die Maschine bleibt nach den wenigen Schritten von selbst stehen.
use crate::gpadio::{MachView, PadIo, MAX_INFLIGHT};
use crate::jogrules::{self, STEP_S};
use crate::texts::Texts;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Takt (TICK_MS in holdJogLogic.ts)
pub const TICK_MS: u64 = 50;
/// sendAndWait(line, 3000) der App
const STEP_WAIT_MS: f64 = 3000.0;

/// Lage, wie hjog.rs sie jedes Mal liest (context() + travelEnv + bedSizeMm + Regler)
#[derive(Clone, Debug, Default)]
pub struct HoldCtx {
    pub connected: bool,
    /// "grbl", "marlin", "ruida", "k40"
    pub protocol: String,
    /// Firmware ohne Version ("Grbl", "grblHAL", "FluidNC" …)
    pub firmware: String,
    pub job_active: bool,
    /// Antasten, Werkzeugwechsel, Makro
    pub busy: bool,
    pub dialog: bool,
    pub focused: bool,
    /// Bettgröße in mm
    pub bed: (f64, f64),
    /// Lage seit einem Alarm unsicher (homeState "lost")
    pub home_lost: bool,
    /// FluidNC ohne gesehene Referenzfahrt
    pub unsure: bool,
    /// Tempo der gewählten Stufe (mm/min)
    pub feed: f64,
}

fn jv(a: &[f64]) -> Vec<Value> {
    a.iter().map(|v| if v.is_finite() { json!(v) } else { Value::Null }).collect()
}
/// `parseFloat(machine.settings.get(k) ?? "")`, nur endlich und > 0 (setting() in hjog.rs)
fn setting_pos(m: &MachView, k: &str) -> Value {
    let v = setting_num(m, k);
    if v.is_finite() && v > 0.0 {
        json!(v)
    } else {
        Value::Null
    }
}
fn setting_num(m: &MachView, k: &str) -> f64 {
    (m.setting)(k).map(|s| crate::importdxf::parse_float(s.trim())).unwrap_or(f64::NAN)
}

/// Zustand der Fahrt (hs in holdJog.ts)
pub struct HoldCore {
    /// gehaltene Richtung
    pub held: Option<[f64; 3]>,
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
    last_sent: f64,
    /// Stopp-Zähler beim letzten Takt
    stops: Option<u64>,
    /// Verbindung/Protokoll/Firmware beim letzten Takt (für den Jog-Abbruch)
    last: (bool, String, String),
}

impl Default for HoldCore {
    fn default() -> Self {
        HoldCore {
            held: None,
            driving: false,
            generation: 0,
            jog_end: [0.0; 3],
            queued_until: 0.0,
            inflight: 0,
            pending: vec![],
            edge_seen: HashSet::new(),
            cancel_at: f64::NEG_INFINITY,
            cancel_retries: 5,
            last_sent: 0.0,
            stops: None,
            last: (false, String::new(), String::new()),
        }
    }
}

fn ctx_json(c: &HoldCtx, state: &str) -> Value {
    json!({
        "connected": c.connected, "protocol": c.protocol, "firmware": c.firmware, "state": state, "jobActive": c.job_active,
        "busy": c.busy, "dialog": c.dialog, "focused": c.focused,
    })
}

impl HoldCore {
    /// muss der Takt noch laufen? (Fahrt, gehalten oder Abbruch wird noch wiederholt)
    pub fn active(&self, t: f64) -> bool {
        self.held.is_some() || self.driving || !self.pending.is_empty() || (self.cancel_retries < 5 && t - self.cancel_at <= 1000.0)
    }

    fn send_cancel(&mut self, t: f64, io: &mut dyn PadIo) {
        self.last_sent = t;
        // nie GRBL-Bytes an Marlin, Ruida oder K40
        let (conn, proto, fw) = &self.last;
        if !*conn || !jogrules::hold_supported(proto, fw) {
            return;
        }
        io.realtime(crate::machine::RT_JOG_CANCEL);
    }

    /// stopDrive: Fahrt sofort beenden (0x85); nichts, wenn gerade nicht gefahren wird
    fn stop_drive(&mut self, t: f64, io: &mut dyn PadIo) {
        if !self.driving {
            return;
        }
        self.driving = false;
        self.generation += 1;
        // nur ein Schritt, der beim Abbruch noch unterwegs war, kann danach ankommen – dann den Abbruch wiederholen
        self.cancel_retries = if self.inflight > 0 { 0 } else { 5 };
        self.inflight = 0;
        self.cancel_at = t;
        self.send_cancel(t, io);
    }

    /// endHold: anhalten und den Knopf freigeben; why = Meldung (nicht beim normalen Loslassen)
    fn end_hold(&mut self, why: Option<&str>, t: f64, io: &mut dyn PadIo, tx: &Texts) {
        self.held = None;
        self.stop_drive(t, io);
        match why {
            Some("failed") => io.log(tx.t("hj.failed")),
            Some(w) => io.log(tx.tv("hj.stopped", &[("why", tx.t(&format!("hj.why.{w}")))])),
            None => {}
        }
    }

    /// holdRelease: losgelassen (oder Maus raus, Fokus weg …) – sofort anhalten
    pub fn release(&mut self, t: f64, io: &mut dyn PadIo, tx: &Texts) {
        if self.held.is_none() && !self.driving {
            return;
        }
        self.end_hold(None, t, io, tx);
    }

    /// hj_press: true = die Fahrt läuft an; false = geht gerade nicht (Meldung steht in der Konsole)
    #[allow(clippy::too_many_arguments)]
    pub fn press(&mut self, dir: [f64; 3], t: f64, c: &HoldCtx, m: &MachView, stops: u64, io: &mut dyn PadIo, tx: &Texts) -> bool {
        if self.held.is_some() {
            return false; // ein zweiter Knopf fährt nicht zusätzlich
        }
        if !dir.iter().any(|d| *d != 0.0 && !d.is_nan()) {
            return false;
        }
        match jogrules::hold_block(&ctx_json(c, &m.state)) {
            Some("notConnected") => {
                io.log(tx.t("hj.demo"));
                return false;
            }
            Some("protocol") => {
                io.log(tx.t("hj.noProtocol"));
                return false;
            }
            Some("alarm") => {
                io.log(tx.t("m.unlockFirst"));
                return false;
            }
            Some("job") => {
                io.log(tx.t("m.why.job running"));
                return false;
            }
            Some("state") => {
                io.log(tx.tv("m.jogNotIdle", &[("s", m.state.clone())]));
                return false;
            }
            Some(b) => {
                io.log(tx.tv("hj.blocked", &[("why", tx.t(&format!("hj.why.{b}")))]));
                return false;
            }
            None => {}
        }
        self.held = Some(dir);
        self.tick(t, c, m, stops, io, tx); // ohne auf den nächsten Takt zu warten
        self.held.is_some()
    }

    /// Antworten auf geschickte Schritte (das .then von sendAndWait)
    fn acks(&mut self, t: f64, io: &mut dyn PadIo, tx: &Texts) {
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
        // Fehler (z. B. Softlimit, „nicht im Leerlauf“) oder keine Antwort: anhalten, neu drücken nötig
        if failed {
            self.end_hold(Some("failed"), t, io, tx);
        }
    }

    /// hj_tick: anhalten, anfahren, Schritte nachschieben oder den Abbruch wiederholen
    pub fn tick(&mut self, t: f64, c: &HoldCtx, m: &MachView, stops: u64, io: &mut dyn PadIo, tx: &Texts) {
        // jeder Stopp (Knöpfe oben, Gamepad, Trennen …) beendet die Fahrt (holdJogStop)
        if self.stops.is_some_and(|s| s != stops) {
            self.release(t, io, tx);
        }
        self.stops = Some(stops);
        // für den Abbruch zählt, wohin zuletzt gefahren wurde – außer die Verbindung ist weg
        if c.connected || !self.driving {
            self.last = (c.connected, c.protocol.clone(), c.firmware.clone());
        } else {
            self.last.0 = false;
        }
        self.acks(t, io, tx);
        let block = if self.held.is_some() { jogrules::hold_block(&ctx_json(c, &m.state)) } else { None };
        let action = jogrules::hold_action(self.held.is_some(), block.is_some(), self.driving, &m.state, t, self.cancel_at);
        if action == "stop" || (self.held.is_some() && block.is_some()) {
            self.end_hold(block, t, io, tx);
            return;
        }
        if action == "start" {
            self.driving = true;
            self.jog_end = m.wpos;
            self.queued_until = t;
            self.inflight = 0;
            self.edge_seen.clear();
            self.cancel_retries = 5;
        }
        if let (true, Some(dir)) = (self.driving, self.held) {
            self.drive(dir, t, c, m, io, tx);
            return;
        }
        if self.held.is_none() && !self.driving {
            let o = json!({
                "driving": false, "connected": c.connected, "state": m.state, "retries": self.cancel_retries, "now": t,
                "lastSent": self.last_sent, "cancelAt": if self.cancel_at.is_finite() { json!(self.cancel_at) } else { Value::Null },
            });
            if jogrules::should_retry_cancel(&o) {
                self.cancel_retries += 1;
                self.send_cancel(t, io);
            }
        }
    }

    fn drive(&mut self, dir: [f64; 3], t: f64, c: &HoldCtx, m: &MachView, io: &mut dyn PadIo, tx: &Texts) {
        let caps: Vec<Value> = ["$110", "$111", "$112"].iter().map(|k| setting_pos(m, k)).collect();
        let accels: Vec<Value> = ["$120", "$121", "$122"].iter().map(|k| setting_pos(m, k)).collect();
        let v = jogrules::hold_velocity(&jv(&dir), c.feed, &caps);
        let vj: Vec<Value> = v.iter().map(|x| json!(x)).collect();
        let ahead = jogrules::ahead_ms(&vj, &accels);
        let step_ms = STEP_S * 1000.0;
        // höchstens 3 Schritte je Takt, damit nach einer Pause des Fensters nichts auf einmal losgeschickt wird
        for _ in 0..3 {
            if !(self.queued_until - t < ahead && self.inflight < MAX_INFLIGHT) {
                break;
            }
            // Verfahrweg (travelEnv) und Bett – vor jeder Zeile
            let travel = jv(&[setting_num(m, "$130"), setting_num(m, "$131"), setting_num(m, "$132")]);
            let pulloff = setting_num(m, "$27");
            let env = json!({
                "travel": travel,
                "homeDirMask": crate::gcodesim::to_int32(setting_num(m, "$23")),
                "pulloff": if pulloff.is_finite() { json!(pulloff) } else { Value::Null },
                "homed": (crate::gcodesim::to_int32(setting_num(m, "$22")) & 1) == 1 && !c.home_lost,
                "unsure": c.unsure,
                "mpos": jv(&m.mpos), "wpos": jv(&m.wpos),
            });
            let boxes: Vec<Value> = jogrules::travel_box(&env).into_iter().map(|r| r.map(|(a, b)| json!([a, b])).unwrap_or(Value::Null)).collect();
            let (bw, bh) = jogrules::jog_bed(c.bed.0, c.bed.1, &jv(&m.mpos), &jv(&m.wpos), &boxes);
            let step = jogrules::plan_hold_step(&vj, &jv(&self.jog_end), bw, bh, &boxes, STEP_S);
            for e in step["edges"].as_array().cloned().unwrap_or_default() {
                let axis = e["axis"].as_u64().unwrap_or(0) as usize;
                let why = e["why"].as_str().unwrap_or("");
                let reached = e["reached"] == json!(true);
                if !self.edge_seen.insert(format!("{axis}{why}{reached}")) {
                    continue;
                }
                let ax = ["X", "Y", "Z"].get(axis).copied().unwrap_or("?").to_string();
                if why == "travel" {
                    io.log(tx.tv("hj.travelEdge", &[("axis", ax)]));
                } else {
                    let b = if axis != 0 { bh } else { bw };
                    io.log(tx.tv(if reached { "jog.atEdge" } else { "jog.toEdge" }, &[("axis", ax), ("b", crate::jsmath::js_num(b))]));
                }
            }
            let line = step["line"].as_str().unwrap_or("").to_string();
            if line.is_empty() {
                return; // an der Grenze: nichts schicken, bis losgelassen wird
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
                    self.end_hold(Some("failed"), t, io, tx);
                    return;
                }
            }
        }
    }
}

// ------------------------------------------------------------------ im Fenster

/// Takt an der Verbindung im Fenster-Faden: Meldungen kommen in die Konsole
struct UiIo {
    m: Option<crate::machine::Machine>,
    w: std::sync::Arc<crate::probeio::Watch>,
    logs: Vec<String>,
}
impl PadIo for UiIo {
    fn realtime(&mut self, b: u8) {
        if let Some(m) = &self.m {
            let _ = m.realtime(b); // Verbindung weg: die Warteschlange läuft von selbst leer
        }
    }
    fn send(&mut self, line: &str) -> Option<u64> {
        self.m.as_ref()?.send_line(line).ok()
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
    fn action(&mut self, _: &str) {}
}

/// was das Fenster sich merkt
pub struct HoldUi {
    pub core: HoldCore,
    t0: std::time::Instant,
    /// gehaltene Pfeiltaste (auch ohne Haltemodus: Wiederholung und zweite Taste fahren nie)
    pub key: Option<egui::Key>,
    /// Pfeil-Knopf gehalten: Some(Fahrt angelaufen?) – und in welchem Bild zuletzt gesehen
    btn: Option<bool>,
    btn_pass: u64,
}

impl Default for HoldUi {
    fn default() -> Self {
        HoldUi { core: HoldCore::default(), t0: std::time::Instant::now(), key: None, btn: None, btn_pass: 0 }
    }
}

use crate::App;
use eframe::egui;

impl App {
    fn hold_now(&self) -> f64 {
        self.b3.hold.t0.elapsed().as_secs_f64() * 1000.0
    }

    fn hold_ctx(&self, ctx: &egui::Context) -> HoldCtx {
        let focused = ctx.input(|i| i.viewport().focused) != Some(false) && ctx.input(|i| i.viewport().minimized) != Some(true);
        let fw = self.link.firmware.as_deref().and_then(|f| f.split_whitespace().next()).unwrap_or("").to_string();
        let home = self.link.home_state();
        HoldCtx {
            connected: self.link.connected(),
            protocol: self.link.protocol().to_string(),
            unsure: fw == "FluidNC" && home != crate::mach::Home::Homed,
            firmware: fw,
            job_active: self.link.has_job() || self.link.job.is_some(),
            busy: self.probe.busy() || self.tc.busy() || self.b3.mac.running(),
            dialog: ctx.memory(|m| m.top_modal_layer().is_some()) || self.b3.mac.dialog_open(),
            focused,
            bed: (self.project.bed[0], self.project.bed[1]),
            home_lost: self.link.home_lost(),
            feed: self.mui.feed(),
        }
    }

    /// Takt, Drücken oder Loslassen mit dem Stand dieses Bilds
    fn hold_run(&mut self, ctx: &egui::Context, what: Option<Option<[f64; 3]>>) -> bool {
        let c = self.hold_ctx(ctx);
        let t = self.hold_now();
        let snap = self.link.watch.snap();
        let w = self.link.watch.clone();
        let get = move |k: &str| w.setting(k);
        let m = MachView { state: snap.state.clone(), mpos: snap.mpos, wpos: snap.wpos, setting: &get };
        let mut io = UiIo { m: self.link.handle(), w: self.link.watch.clone(), logs: vec![] };
        let stops = self.link.stops();
        let tx = Texts::new(&self.tx.lang);
        let r = match what {
            None => {
                self.b3.hold.core.tick(t, &c, &m, stops, &mut io, &tx);
                true
            }
            Some(Some(dir)) => self.b3.hold.core.press(dir, t, &c, &m, stops, &mut io, &tx),
            Some(None) => {
                self.b3.hold.core.release(t, &mut io, &tx);
                true
            }
        };
        for l in io.logs {
            self.log(l);
        }
        if self.b3.hold.core.active(t) {
            ctx.request_repaint_after(std::time::Duration::from_millis(TICK_MS));
        }
        r
    }

    /// Fahrt beginnen (Pfeil-Knopf oder Taste im Haltemodus); false = geht nicht (Meldung steht da)
    pub fn hold_press(&mut self, dir: [f64; 3], ctx: &egui::Context) -> bool {
        self.hold_run(ctx, Some(Some(dir)))
    }

    /// losgelassen: sofort anhalten
    pub fn hold_release(&mut self, ctx: &egui::Context) {
        self.hold_run(ctx, Some(None));
    }

    /// Wird gerade gehalten gefahren (Knopf oder Taste)?
    pub(crate) fn hold_active(&self) -> bool {
        self.b3.hold.btn.is_some() || self.b3.hold.core.active(self.hold_now())
    }

    /// jedes Bild (nach den Tasten): Knopf nicht mehr zu sehen → anhalten; Takt
    pub fn holdjog_poll(&mut self, ctx: &egui::Context) {
        if self.b3.hold.btn.is_some() && self.b3.hold.btn_pass + 1 < ctx.cumulative_pass_nr() {
            // der Reiter mit den Pfeilen ist weg (oder wurde nicht gezeichnet)
            self.b3.hold.btn = None;
            self.hold_release(ctx);
        }
        let t = self.hold_now();
        if self.b3.hold.core.active(t) {
            self.hold_run(ctx, None);
        }
    }

    /// Pfeil-Knöpfe im Haltemodus: `want` = Richtung des Knopfs, auf dem die Maus gerade gedrückt ist
    pub fn hold_buttons(&mut self, want: Option<[f64; 3]>, ctx: &egui::Context) {
        match (want, self.b3.hold.btn) {
            (Some(d), None) => {
                self.b3.hold.btn_pass = ctx.cumulative_pass_nr();
                let ok = self.b3.hold.key.is_none() && self.hold_press(d, ctx);
                self.b3.hold.btn = Some(ok);
            }
            (Some(_), Some(_)) => self.b3.hold.btn_pass = ctx.cumulative_pass_nr(),
            (None, Some(started)) => {
                self.b3.hold.btn = None;
                if started {
                    self.hold_release(ctx);
                }
            }
            (None, None) => {}
        }
    }

    /// Haken „Fahren, solange gedrückt“ unter dem Tastatur-Haken (mit Hinweis, wenn die Steuerung es nicht kann)
    pub fn hold_toggle(&mut self, ui: &mut egui::Ui) {
        use crate::theme::{self, WARNING, W};
        let mut on = self.mui.hold;
        let r = crate::rpsect::check(ui, &self.tx.t("hj.hold"), &mut on, true).on_hover_text(self.tx.t("hj.holdTip"));
        if r.changed() {
            self.hold_release(ui.ctx());
            self.mui.hold = on;
            r.surrender_focus();
        }
        let fw = self.link.firmware.as_deref().and_then(|f| f.split_whitespace().next()).unwrap_or("").to_string();
        if self.mui.hold && self.link.connected() && !jogrules::hold_supported(self.link.protocol(), &fw) {
            ui.add(egui::Label::new(egui::RichText::new(self.tx.t("hj.unsupported")).font(theme::font(9.4, W::Regular)).color(WARNING)).wrap());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakegrbl::{Board, Contact};
    use crate::mach::Link;
    use crate::machine::RT_STATUS;
    use crate::probeio::Watch;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    struct TestIo {
        m: crate::machine::Machine,
        w: Arc<Watch>,
        logs: Vec<String>,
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
        fn action(&mut self, _: &str) {}
    }

    fn setup() -> (Link, Board, TestIo) {
        let none: Contact = Box::new(|_| false);
        let (b, rd, wr) = Board::start([100.0, 100.0, 50.0], [0.0; 3], none);
        let mut link = Link::default();
        link.attach(rd, wr);
        let t0 = Instant::now();
        let h = link.handle().unwrap();
        let _ = h.send_line("$$");
        while (link.watch.snap().reports == 0 || link.watch.setting("$130").is_none()) && t0.elapsed() < Duration::from_secs(3) {
            let _ = h.realtime(RT_STATUS);
            std::thread::sleep(Duration::from_millis(20));
        }
        let io = TestIo { m: h, w: link.watch.clone(), logs: vec![] };
        (link, b, io)
    }

    fn ctx() -> HoldCtx {
        HoldCtx {
            connected: true,
            protocol: "grbl".into(),
            firmware: "Grbl".into(),
            focused: true,
            bed: (400.0, 300.0),
            feed: 1000.0,
            // Schein-Board meldet $22=1: ohne „unsicher“ begrenzte der Verfahrweg (Maschinen-Lage ≤ 0) jede Fahrt
            home_lost: true,
            ..Default::default()
        }
    }

    /// so oft takten, wie die Zeit reicht (Status wird nachgefragt)
    fn run(core: &mut HoldCore, link: &Link, io: &mut TestIo, c: &HoldCtx, t0: Instant, ms: u64, tx: &Texts) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let _ = io.m.realtime(RT_STATUS);
            std::thread::sleep(Duration::from_millis(TICK_MS));
            let snap = link.watch.snap();
            let w = link.watch.clone();
            let get = move |k: &str| w.setting(k);
            let m = MachView { state: snap.state.clone(), mpos: snap.mpos, wpos: snap.wpos, setting: &get };
            core.tick(t0.elapsed().as_secs_f64() * 1000.0, c, &m, link.stops(), io, tx);
        }
    }

    fn view(link: &Link) -> (String, [f64; 3], [f64; 3]) {
        let s = link.watch.snap();
        (s.state, s.mpos, s.wpos)
    }

    /// Halten fährt in kurzen Schritten wie die App (gleiche Zeilen aus plan_hold_step), Loslassen schickt 0x85
    #[test]
    fn holding_drives_in_short_steps_and_release_cancels() {
        let tx = Texts::new("en");
        let (link, b, mut io) = setup();
        let mut core = HoldCore::default();
        let c = ctx();
        let t0 = Instant::now();
        let (st, mpos, wpos) = view(&link);
        let w = link.watch.clone();
        let get = move |k: &str| w.setting(k);
        let m = MachView { state: st, mpos, wpos, setting: &get };
        assert!(core.press([1.0, 0.0, 0.0], t0.elapsed().as_secs_f64() * 1000.0, &c, &m, link.stops(), &mut io, &tx));
        run(&mut core, &link, &mut io, &c, t0, 600, &tx);
        let lines: Vec<String> = b.lines().into_iter().filter(|l| l.starts_with("$J=")).collect();
        assert!(lines.len() >= 3, "{lines:?}");
        // 1000 mm/min · 0,1 s = 1,667 mm je Schritt
        assert!(lines.iter().all(|l| l == "$J=G21 G91 X1.667 F1000"), "{lines:?}");
        assert!(core.driving);
        core.release(t0.elapsed().as_secs_f64() * 1000.0, &mut io, &tx);
        assert!(!core.driving && core.held.is_none());
        std::thread::sleep(Duration::from_millis(100));
        let log = b.lines();
        let cancel = log.iter().rposition(|l| l == "<0x85>").expect("0x85");
        // nach dem Abbruch kein neuer Schritt
        run(&mut core, &link, &mut io, &c, t0, 300, &tx);
        let after = b.lines()[cancel + 1..].iter().filter(|l| l.starts_with("$J=")).count();
        assert_eq!(after, 0);
        assert!(!core.active(t0.elapsed().as_secs_f64() * 1000.0 + 2000.0));
    }

    /// Fokus weg (oder ein Dialog) hält sofort an, mit Meldung; danach muss neu gedrückt werden
    #[test]
    fn focus_loss_stops_and_needs_a_new_press() {
        let tx = Texts::new("en");
        let (link, b, mut io) = setup();
        let mut core = HoldCore::default();
        let mut c = ctx();
        let t0 = Instant::now();
        let (st, mpos, wpos) = view(&link);
        let w = link.watch.clone();
        let get = move |k: &str| w.setting(k);
        let m = MachView { state: st, mpos, wpos, setting: &get };
        assert!(core.press([0.0, 1.0, 0.0], t0.elapsed().as_secs_f64() * 1000.0, &c, &m, link.stops(), &mut io, &tx));
        run(&mut core, &link, &mut io, &c, t0, 300, &tx);
        assert!(core.driving);
        c.focused = false;
        run(&mut core, &link, &mut io, &c, t0, 60, &tx);
        assert!(!core.driving && core.held.is_none());
        // gesendet ist schon; das Schein-Board (eigener Faden) liest es bei hoher Last etwas später
        let sent = Instant::now();
        while !b.lines().contains(&"<0x85>".to_string()) && sent.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(b.lines().contains(&"<0x85>".to_string()));
        assert!(io.logs.contains(&tx.tv("hj.stopped", &[("why", tx.t("hj.why.focus"))])), "{:?}", io.logs);
        // Fokus wieder da: fährt nicht von selbst weiter
        c.focused = true;
        let n = b.lines().iter().filter(|l| l.starts_with("$J=")).count();
        run(&mut core, &link, &mut io, &c, t0, 300, &tx);
        assert_eq!(b.lines().iter().filter(|l| l.starts_with("$J=")).count(), n);
    }

    /// ein Stopp (Zähler) beendet die Fahrt; ohne Verbindung oder an einer Nicht-GRBL-Steuerung fährt nichts
    #[test]
    fn stop_and_blocks() {
        let tx = Texts::new("en");
        let (link, b, mut io) = setup();
        let mut core = HoldCore::default();
        let c = ctx();
        let t0 = Instant::now();
        let (st, mpos, wpos) = view(&link);
        let w = link.watch.clone();
        let get = move |k: &str| w.setting(k);
        let m = MachView { state: st.clone(), mpos, wpos, setting: &get };
        assert!(core.press([-1.0, 0.0, 0.0], 0.0, &c, &m, link.stops(), &mut io, &tx));
        run(&mut core, &link, &mut io, &c, t0, 300, &tx);
        assert!(core.driving);
        link.stop().unwrap();
        run(&mut core, &link, &mut io, &c, t0, 60, &tx);
        assert!(!core.driving && core.held.is_none());
        assert!(b.lines().contains(&"<0x85>".to_string()));
        // gesperrt: Meldung, keine Fahrt
        let mut core = HoldCore::default();
        for (patch, key) in [
            (HoldCtx { protocol: "marlin".into(), ..ctx() }, tx.t("hj.noProtocol")),
            (HoldCtx { connected: false, ..ctx() }, tx.t("hj.demo")),
            (HoldCtx { job_active: true, ..ctx() }, tx.t("m.why.job running")),
            (HoldCtx { busy: true, ..ctx() }, tx.tv("hj.blocked", &[("why", tx.t("hj.why.busy"))])),
        ] {
            io.logs.clear();
            assert!(!core.press([1.0, 0.0, 0.0], 0.0, &patch, &m, link.stops(), &mut io, &tx));
            assert_eq!(io.logs, [key]);
        }
        let alarm = MachView { state: "Alarm".into(), mpos, wpos, setting: &get };
        io.logs.clear();
        assert!(!core.press([1.0, 0.0, 0.0], 0.0, &c, &alarm, link.stops(), &mut io, &tx));
        assert_eq!(io.logs, [tx.t("m.unlockFirst")]);
    }

    /// am Bettrand: gekürzter Schritt, Meldung einmal, dann nichts mehr
    #[test]
    fn edge_of_the_bed() {
        let tx = Texts::new("en");
        let (link, b, mut io) = setup();
        let mut core = HoldCore::default();
        let c = HoldCtx { bed: (101.0, 300.0), ..ctx() };
        let t0 = Instant::now();
        let (st, mpos, wpos) = view(&link);
        let w = link.watch.clone();
        let get = move |k: &str| w.setting(k);
        let m = MachView { state: st, mpos, wpos, setting: &get };
        assert!(core.press([1.0, 0.0, 0.0], 0.0, &c, &m, link.stops(), &mut io, &tx));
        run(&mut core, &link, &mut io, &c, t0, 600, &tx);
        let lines: Vec<String> = b.lines().into_iter().filter(|l| l.starts_with("$J=")).collect();
        let total: f64 = lines.iter().map(|l| l.split_whitespace().nth(2).unwrap()[1..].parse::<f64>().unwrap()).sum();
        assert!((total - 1.0).abs() < 1e-9, "{lines:?}");
        assert_eq!(io.logs.iter().filter(|l| l.contains("X")).count(), 2, "{:?}", io.logs);
        core.release(t0.elapsed().as_secs_f64() * 1000.0, &mut io, &tx);
    }
}
