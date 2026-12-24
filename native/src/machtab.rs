//! MASCHINE-REITER IM PROBESTÜCK: Verbinden (USB oder Netz), Fahren, Status & Position – GRBL-Familie, Marlin, Ruida
//! und K40 (welches, sagt die gewählte Maschine wie isRuidaMachine/isMarlinMachine/isK40Machine der App).
//! Aufbau wie in der App (core/src/rightpanel.rs, src-ui/connw.rs). Die Verbindung selbst ist mach.rs, die Suchen
//! (📡 Netzwerk, USB) connfind.rs.
//!
//! Sicherheit (.claude/skills/machine-safety): Stopp steht in der Job-Leiste über den Reitern und ist immer sichtbar.
//! Fahren nur, wenn die Maschine steht oder schon joggt, X/Y höchstens bis zum Bettrand (ohne eigenen Nullpunkt).
//! Während eines Jobs gehen nur Pause und Stopp. Nichts davon ist an einer echten Maschine ausprobiert.
use crate::connfind::{self, NetDev, UsbEv, UsbScan};
use crate::mach::{self, Link};
use crate::protos::{self, ConnOpts};
use crate::run;
use crate::serial::PortEntry;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{ACCENT, BG_INPUT, BORDER, DANGER, MUTED, SUCCESS, TEXT, WARNING};
use crate::{connauto, rpsect, App};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// Eintrag „Netzwerk (IP-Adresse)“ in der Port-Liste
pub const NET: &str = "net";
const BAUDS: [u32; 5] = [115200, 250000, 230400, 57600, 9600];
/// Schritte der Pfeile in mm (jogStepsMm in src/units.ts)
const STEPS: [(f64, &str); 4] = [(0.1, "0.1"), (1.0, "1"), (10.0, "10"), (100.0, "100")];
/// bei Zoll: 0.001 / 0.01 / 0.1 / 1 in, gerechnet und geschickt wird weiter in mm
const STEPS_IN: [(f64, &str); 4] = [(0.0254, "0.001"), (0.254, "0.01"), (2.54, "0.1"), (25.4, "1")];
const LEVELS: [&str; 3] = ["slow", "medium", "fast"];
/// Tempo-Stufen ab Werk (default_prefs in jogrules.rs), Regler 50 … 5000 mm/min
const FEEDS: [f64; 3] = [200.0, 1000.0, 3000.0];
const FEED_MIN: f64 = 50.0;
const FEED_MAX: f64 = 5000.0;
pub const STORE_KEY: &str = "machine";

/// was der Reiter sich merkt (Port, Baud, IP, Schritt, Tempo)
pub struct MachUi {
    pub ports: Vec<PortEntry>,
    pub scanned: bool,
    pub port: String,
    pub ip: String,
    pub baud: u32,
    pub step: f64,
    /// eigene Schrittweite in mm (Feld neben den Schritten): gilt, solange eine Zahl über 0 darin steht; nicht gemerkt
    pub custom: String,
    pub level: usize,
    pub feeds: [f64; 3],
    /// „Fahren, solange gedrückt“ (prefs.hold in connw.rs)
    pub hold: bool,
    /// Ziel des laufenden Jog-Schritts (die gemeldete Lage hinkt hinterher)
    jog_end: Option<[f64; 3]>,
    /// IP-Adresse der Ruida-Steuerung (eigenes Feld wie KEY_RUIDA_IP der App)
    pub ruida_ip: String,
    /// K40: so viele Boards am USB (beim letzten Suchen), gewählt ist `k40_index`
    pub k40_n: usize,
    pub k40_index: usize,
    /// für welches Protokoll die Port-Liste zuletzt gebaut wurde
    list_for: &'static str,
    /// zuletzt gefundene GRBL-Maschinen im Netz (KEY_NET_FOUND, höchstens 8)
    pub found: Vec<NetDev>,
    /// 📡-Suche läuft: Antwort und, bei der Neu-Suche nach einer nicht erreichbaren Adresse, die alte Adresse
    net: Option<(Receiver<connfind::NetResult>, Option<String>)>,
    /// Ergebnis der 📡-Suche zum Anzeigen (eigene Adresse, Geräte)
    net_list: Option<(String, Vec<NetDev>)>,
    /// USB-Suche: Fenster offen, Suche, Zeile darunter, Funde
    usb_open: bool,
    usb: Option<UsbScan>,
    usb_status: String,
    usb_hits: Vec<crate::portscan::Found>,
    /// läuft ein Job? (fragt die USB-Suche vor jeder Baudrate)
    usb_job: Arc<AtomicBool>,
}

impl Default for MachUi {
    fn default() -> Self {
        MachUi {
            ports: Vec::new(),
            scanned: false,
            port: String::new(),
            ip: String::new(),
            baud: 115200,
            step: 1.0,
            custom: String::new(),
            level: 1,
            feeds: FEEDS,
            hold: false,
            jog_end: None,
            ruida_ip: String::new(),
            k40_n: 0,
            k40_index: 0,
            list_for: "",
            found: Vec::new(),
            net: None,
            net_list: None,
            usb_open: false,
            usb: None,
            usb_status: String::new(),
            usb_hits: Vec::new(),
            usb_job: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Verbindungs-Felder, die je Maschine gelten (slots.rs)
#[derive(Debug, Clone, PartialEq)]
pub struct ConnForm {
    pub port: String,
    pub ip: String,
    pub baud: u32,
    pub ruida_ip: String,
    pub k40_index: usize,
    jog_end: Option<[f64; 3]>,
}

impl Default for ConnForm {
    fn default() -> Self {
        ConnForm { port: String::new(), ip: String::new(), baud: 115200, ruida_ip: String::new(), k40_index: 0, jog_end: None }
    }
}

fn clamp_feed(v: f64) -> f64 {
    if v.is_finite() {
        v.round().clamp(FEED_MIN, FEED_MAX)
    } else {
        FEEDS[1]
    }
}

impl MachUi {
    /// Andere Maschine: ihre Felder einsetzen. Eine laufende Netzwerk-Suche galt der alten (sie verbindet sonst hier)
    pub fn swap_form(&mut self, f: &mut ConnForm) {
        std::mem::swap(&mut self.port, &mut f.port);
        std::mem::swap(&mut self.ip, &mut f.ip);
        std::mem::swap(&mut self.baud, &mut f.baud);
        std::mem::swap(&mut self.ruida_ip, &mut f.ruida_ip);
        std::mem::swap(&mut self.k40_index, &mut f.k40_index);
        std::mem::swap(&mut self.jog_end, &mut f.jog_end);
        (self.net, self.net_list, self.usb_open, self.scanned) = (None, None, false, false);
    }
    pub fn load(raw: Option<String>) -> Self {
        let mut m = MachUi::default();
        let Some(v) = raw.and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return m };
        if let Some(p) = v["port"].as_str() {
            m.port = p.chars().take(200).collect();
        }
        if let Some(ip) = v["ip"].as_str() {
            m.ip = ip.chars().take(200).collect();
        }
        if let Some(b) = v["baud"].as_u64().filter(|b| BAUDS.contains(&(*b as u32))) {
            m.baud = b as u32;
        }
        if let Some(s) = v["step"].as_f64().filter(|s| STEPS.iter().chain(&STEPS_IN).any(|(x, _)| x == s)) {
            m.step = s;
        }
        if let Some(l) = v["level"].as_u64().filter(|l| (*l as usize) < LEVELS.len()) {
            m.level = l as usize;
        }
        if let Some(f) = v["feeds"].as_array() {
            for (i, x) in f.iter().take(3).enumerate() {
                if let Some(n) = x.as_f64() {
                    m.feeds[i] = clamp_feed(n);
                }
            }
        }
        m.hold = v["hold"].as_bool().unwrap_or(false);
        if let Some(ip) = v["ruidaIp"].as_str() {
            m.ruida_ip = ip.chars().take(200).collect();
        }
        if let Some(f) = v["found"].as_array() {
            m.found = f.iter().filter_map(NetDev::from_json).take(8).collect();
        }
        m
    }

    pub fn to_json(&self) -> String {
        let found: Vec<Value> = self.found.iter().map(NetDev::to_json).collect();
        json!({ "port": self.port, "ip": self.ip, "baud": self.baud, "step": self.step, "level": self.level, "feeds": self.feeds, "hold": self.hold, "ruidaIp": self.ruida_ip, "found": found }).to_string()
    }

    pub(crate) fn feed(&self) -> f64 {
        self.feeds[self.level.min(2)]
    }

    /// eigene Schrittweite, wenn eine gültige Zahl über 0 im Feld steht
    fn own_step(&self) -> Option<f64> {
        Some(crate::rpanel::parse_float(&self.custom)).filter(|v| v.is_finite() && *v > 0.0)
    }
    /// Schrittweite der Pfeile in mm (distance in connw.rs)
    pub fn step_now(&self) -> f64 {
        self.own_step().unwrap_or(self.step)
    }
    /// Schritte der gewählten Einheit. Passt der bisherige nicht dazu (gerade umgeschaltet), gilt der größte, der nicht
    /// größer ist als er (jogStepIndex) – Umschalten macht nie unbemerkt einen größeren Sprung
    pub(crate) fn steps(&mut self, inch: bool) -> [(f64, &'static str); 4] {
        let all = if inch { STEPS_IN } else { STEPS };
        if !all.iter().any(|(v, _)| *v == self.step) {
            self.step = all[crate::units::jog_step_index(self.step, inch)].0;
        }
        all
    }

    /// wohin verbunden wird: USB-Port oder "tcp://IP"
    pub fn target(&self) -> Option<String> {
        if self.port == NET {
            let ip = self.ip.trim();
            (!ip.is_empty()).then(|| format!("tcp://{ip}"))
        } else {
            (!self.port.is_empty()).then(|| self.port.clone())
        }
    }
}

/// Port so, wie die Liste ihn zeigt: Name und (Chip)
fn port_label(p: &PortEntry) -> String {
    let name = p.name.strip_prefix("/dev/").unwrap_or(&p.name);
    if p.chip.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({})", p.chip)
    }
}

/// K40-Board in der Liste (k40_opts in src-wasm/connlist.rs, ohne das Stecker-Zeichen): eines → „K40 USB“, mehrere
/// nummeriert, keines → „K40 USB – nicht gefunden“
fn k40_label(tx: &crate::texts::Texts, n: usize, i: usize) -> String {
    if n == 0 {
        format!("{} – {}", tx.t("m.k40Usb"), tx.t("m.k40NotFound"))
    } else if n > 1 {
        format!("{} {}", tx.t("m.k40Usb"), i + 1)
    } else {
        tx.t("m.k40Usb")
    }
}

/// Kopf des Zustands („Hold:0“ → „Hold“)
fn head(state: &str) -> &str {
    state.split(':').next().unwrap_or("")
}

/// Farbe des Zustands-Schilds
pub fn state_color(state: &str) -> Color32 {
    match head(state) {
        "Idle" => SUCCESS,
        "Run" | "Jog" | "Home" => ACCENT,
        "Hold" | "Door" | "Check" | "ToolChange" | "Sleep" => WARNING,
        "Alarm" => DANGER,
        _ => MUTED,
    }
}

/// Art eines Knopfs im Pfeil-Feld: Pfeil mit Schriftfarbe oder der grüne Abbruch in der Mitte
#[derive(Clone, Copy)]
enum Key {
    Arrow(Color32),
    Stop,
}

/// Welche Knöpfe unter „Status & Position“ es gibt (not-ruida / not-k40 / not-lathe in rightpanel.rs)
pub(crate) fn button_shown(id: &str, proto: &str, lathe: bool) -> bool {
    let (ruida, k40) = (proto == "ruida", proto == "k40");
    match id {
        "unlock" => !ruida,
        "zeroXY" => !lathe && !ruida && !k40,
        "zeroZ" => !ruida && !k40,
        "gotoZero" => !lathe,
        "zeroHome" => !lathe && !ruida && !k40 && proto != "marlin",
        _ => true,
    }
}

fn fmt_mm(v: f64) -> String {
    format!("{v:.2}")
}

impl App {
    /// jedes Bild: Nachrichten der Maschine in die Konsole
    pub fn machine_poll(&mut self, ctx: &egui::Context) {
        self.net_poll(ctx);
        self.usb_poll(ctx);
        self.machine_tick(ctx);
        // beim Verbinden: Bett lesen, Referenzfahrt nur nach Rückfrage (connauto.rs)
        self.auto_conn_frame(ctx);
    }

    /// Was von der Maschine kam, ohne Fenster – läuft auch mit verdecktem Fenster weiter (hidden.rs)
    pub(crate) fn machine_tick(&mut self, ctx: &egui::Context) {
        let had_done = self.link.last_done.is_some();
        for l in self.link.poll(&self.tx) {
            if !l.is_empty() {
                // Antwort auf M119 (Marlin) für die Lämpchen (pintab.rs)
                self.pin_marlin_line(&l);
                self.log(l);
            }
        }
        // Maschinen im Hintergrund: Meldungen, Job-Ende, Abriss (slots.rs)
        self.slots_tick();
        // Laufzeiten mitzählen (upkeepwin.rs)
        self.upkeep_tick();
        // Auftrag aus der Liste fertig? (joblistui.rs)
        self.jl_tick();
        // Zeitraffer der Kamera (camwin.rs)
        self.lapse_tick(ctx);
        // verstellte Werte merken (livewin.rs)
        self.live_tick();
        self.pin_poll(ctx);
        self.vfd_poll(ctx);
        // Job zu Ende: Plasma-Einstiche zählen (a11b.rs)
        if let (false, Some((acked, total))) = (had_done, self.link.last_done) {
            self.pierces_after_job(acked, total);
        }
        if self.link.job.as_ref().is_none_or(|j| j.paused) || !self.link.connected() {
            // nach dem Job, in seiner Pause (oder ohne Verbindung) gibt es keinen offenen Jog-Schritt mehr
            if !self.link.state.starts_with("Jog") {
                self.mui.jog_end = None;
            }
        }
    }

    /// Text des Zustands-Schilds
    pub fn state_text(&self) -> String {
        if self.sg.demo.is_some() {
            return self.tx.t("nat.demo.badge");
        }
        if !self.link.connected() {
            return self.tx.t("m.state.Offline");
        }
        let h = head(&self.link.state);
        if h.is_empty() {
            return "…".into();
        }
        let k = format!("m.state.{h}");
        if self.tx.has_key(&k) {
            self.tx.t(&k)
        } else {
            h.to_string()
        }
    }

    pub(crate) fn err_line(&mut self, e: String) {
        let text = match e.as_str() {
            "not connected" => self.tx.t("conn.connectFirst"),
            "job" => self.tx.t("sp.jobRunning"),
            // Job-Pause, aber die Steuerung steht noch nicht (oder im Vorschub-Halt): hand_ok in mach.rs
            "hold" | "wait" => {
                let s = self.state_text();
                self.tx.tv("m.jogNotIdle", &[("s", s)])
            }
            _ => format!("{} {e}", self.tx.t("log.error")),
        };
        self.log(text);
    }

    /// Stopp (Job-Leiste): tut immer etwas, was zum Zustand passt
    pub fn machine_stop(&mut self) {
        self.vfd_halt();
        // Vorführung ohne Maschine: nur sie beenden, gesendet wurde nie etwas
        if self.demo_stop() && !self.link.connected() {
            return;
        }
        self.tc_on_stop();
        let job = self.link.has_job();
        match self.link.stop() {
            Ok(()) => {
                let k = if job { "m.stopping" } else { "m.stopNoJob" };
                self.log(self.tx.t(k));
            }
            Err(e) => self.err_line(e),
        }
        self.mui.jog_end = None;
    }

    /// Klick auf Stopp in der Job-Leiste: der Knopf ist nie gesperrt. Reihenfolge wie in der App (main.ts): gehaltenes
    /// Fahren, Senden an den Plotter, dann die Maschine. Ohne Verbindung sagt die Konsole, warum nichts anzuhalten ist
    pub fn stop_click(&mut self, ctx: &egui::Context) {
        let sending = self.plot.sending();
        self.hold_release(ctx);
        self.plot_stop();
        if self.link.connected() || !sending {
            self.machine_stop();
        }
    }

    /// Pause / Weiter (Job-Leiste)
    pub fn machine_pause(&mut self) {
        if self.demo_pause() || self.tc_blocks_pause() {
            return;
        }
        let paused = self.link.job.as_ref().is_some_and(|j| j.paused) || (self.link.job.is_none() && head(&self.link.state) == "Hold");
        let r = if paused { self.link.resume() } else { self.link.pause() };
        if let Err(e) = r {
            self.err_line(e);
        }
    }

    /// Lage X/Y/Z (Werkstück) oben auf jeder Maschinen-Seite (.dro)
    pub(crate) fn dro(&self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        // .dro: drei Spalten mittig, Mono 0,95 rem fett, Einheit klein rechts, Linie darunter (kein Kasten)
        let (r, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
        let p = ui.painter();
        p.line_segment([pos2(r.min.x, r.max.y), pos2(r.max.x, r.max.y)], Stroke::new(1.0, BORDER));
        let pos = self.link.wpos;
        let cols = [Color32::from_rgb(0xff, 0x57, 0x57), Color32::from_rgb(0x34, 0xd1, 0x7b), Color32::from_rgb(0xff, 0xc0, 0x43)];
        let unit_w = 30.0;
        // Drehbank: X und Z. Zahlen in der gewählten Einheit; ohne Verbindung stehen Nullen da wie in der App
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        let axes: &[(usize, &str)] = if lathe { &[(0, "X"), (2, "Z")] } else { &[(0, "X"), (1, "Y"), (2, "Z")] };
        let cw = (w - unit_w) / axes.len() as f32;
        for (k, (i, a)) in axes.iter().enumerate() {
            let i = *i;
            let v = crate::units::fmt_len(pos.map_or(0.0, |p| p[i]), 2.0, crate::unitfld::inch());
            p.text(pos2(r.min.x + cw * (k as f32 + 0.5), r.center().y - 3.0), Align2::CENTER_CENTER, format!("{a} {v}"), theme::mono(12.35), cols[i]);
        }
        p.text(pos2(r.max.x - 4.0, r.center().y - 3.0), Align2::RIGHT_CENTER, crate::unitfld::unit(), theme::font(8.84, W::Semi), MUTED);
        ui.add_space(4.0);
    }

    /// Protokoll der gewählten Maschine (isRuidaMachine/isMarlinMachine/isK40Machine)
    pub(crate) fn saved_proto(&self) -> &'static str {
        protos::saved_protocol(self.mset.saved.as_ref())
    }

    /// Protokoll, nach dem sich die Bereiche richten: das der Verbindung, sonst das der gewählten Maschine
    pub(crate) fn proto_now(&self) -> &'static str {
        if self.link.connected() { self.link.protocol() } else { self.saved_proto() }
    }

    /// Werte für Ruida/K40 wie jetzt eingestellt (ruidaOptions); None bei anderen Verbindungen
    pub(crate) fn conn_opts_now(&self) -> Option<ConnOpts> {
        let p = if self.link.connected() { self.link.protocol() } else { self.saved_proto() };
        if p != "ruida" && p != "k40" {
            return None;
        }
        let st = crate::settings::Settings::load();
        Some(protos::conn_opts(self.project.bed, self.mset.saved.as_ref(), crate::gcode::laser_s_max(&st, &self.tx)))
    }

    /// Ports neu suchen (scan in connw.rs): K40 zählt USB-Boards, sonst serielle Ports; Ruida nimmt ohne Wahl den
    /// FTDI-Port, sonst „Netzwerk“
    fn scan_ports(&mut self) {
        let proto = self.saved_proto();
        self.mui.list_for = proto;
        self.mui.scanned = true;
        if proto == "k40" {
            self.mui.k40_n = crate::usb_k40::count();
            if self.mui.k40_index >= self.mui.k40_n.max(1) {
                self.mui.k40_index = 0;
            }
            return;
        }
        self.mui.ports = Link::ports();
        let has = |p: &str, ports: &[PortEntry]| ports.iter().any(|x| x.name == p);
        match proto {
            "ruida" if self.mui.port.is_empty() || (self.mui.port != NET && !has(&self.mui.port, &self.mui.ports)) => {
                self.mui.port = self.mui.ports.iter().find(|p| p.chip == "FTDI").map(|p| p.name.clone()).unwrap_or_else(|| NET.to_string());
            }
            "marlin" if self.mui.port == NET => self.mui.port.clear(),
            _ => {}
        }
    }

    /// Maschine → Verbinden
    pub fn machine_connect_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("rp.connection");
        rpsect::show(ui, "rp.connection", &t, true, |ui| self.connect_body(ui));
        self.usb_window(ui.ctx());
        self.phone_section(ui);
        self.gpad_section(ui);
        ui.add_space(8.0);
        self.note_untested(ui);
    }

    pub(crate) fn connect_body(&mut self, ui: &mut egui::Ui) {
        self.slots_ui(ui);
        let w = ui.available_width();
        let proto = self.saved_proto();
        // Text unter den Knöpfen (machine-info)
        let mut info = None;
        if self.link.connected() {
            let port = if self.link.protocol() == "k40" { "K40 USB".to_string() } else { self.link.target.strip_prefix("tcp://").unwrap_or(&self.link.target).to_string() };
            info = Some(match &self.link.firmware {
                Some(fw) => {
                    let (name, v) = fw.split_once(' ').unwrap_or((fw.as_str(), ""));
                    self.tx.tv("m.infoConnected", &[("fw", name.to_string()), ("v", v.to_string()), ("port", port)])
                }
                None => self.tx.tv("m.infoWaiting", &[("port", port)]),
            });
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("eject"), &self.tx.t("m.disconnect"), true).clicked() {
                self.disconnect_click();
            }
            let lines = crate::connhelp::board_lines(&self.link.info, self.link.firmware.as_deref().unwrap_or(""), &self.tx);
            if !lines.is_empty() {
                info = info.map(|i| format!("{i}\n{}", lines.join("\n")));
            }
        } else {
            if !self.mui.scanned || self.mui.list_for != proto {
                self.scan_ports();
            }
            self.port_rows(ui, proto);
        }
        // beim Verbinden: Bett lesen, Referenzfahrt – die fährt nie von selbst, es kommt immer erst die Frage (connauto.rs)
        let (mut bed, mut home) = connauto::load(&crate::settings::Settings::load());
        let mut changed = false;
        if proto != "k40" {
            let (t, tip) = (self.tx.t("conn.autoBed"), self.tx.t("conn.autoBedTip"));
            changed |= rpsect::check_icon(ui, &mut self.icons, "setSquare", &t, &mut bed, true).on_hover_text(tip).changed();
        }
        if proto != "ruida" && proto != "k40" {
            let (t, tip) = (self.tx.t("conn.autoHome"), self.tx.t("conn.autoHomeTip"));
            changed |= rpsect::check_icon(ui, &mut self.icons, "home", &t, &mut home, true).on_hover_text(tip).changed();
        }
        if changed {
            crate::rpanel::store_keys(self, &[(connauto::AUTO_KEY, connauto::stored(bed, home))]);
        }
        if !self.link.connected() {
            self.net_list_ui(ui);
            // Hinweis wie show_info der App
            info = match proto {
                "k40" => Some(self.tx.t("m.k40Hint")),
                "ruida" => Some(format!("{}\n{}", self.tx.t(if self.mui.port == NET { "m.ruidaNetHint" } else { "m.ruidaUsbHint" }), self.tx.t("m.ruidaOther"))),
                _ if self.mui.port == NET => Some(self.tx.t("m.netHint")),
                // was an diesem USB-Chip meistens hängt
                _ => self.mui.ports.iter().find(|p| p.name == self.mui.port && !p.chip.is_empty()).map(|p| {
                    let hint = crate::connhelp::chip_hint(&p.chip).map(|k| self.tx.t(k)).unwrap_or_default();
                    self.tx.tv("m.infoChip", &[("chip", p.chip.to_string()), ("hint", hint)])
                }),
            };
        } else if self.wifi_possible() {
            let t = self.tx.t("wifi.title");
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("wifi"), &t, true).on_hover_text(self.tx.t("wifi.btnTip")).clicked() {
                self.wifi_open();
            }
        }
        if let Some(h) = info {
            rpsect::hint(ui, &h, MUTED);
        }
        self.machine_line(ui);
    }

    /// Port, Suchen, Adresse/Baud und „Verbinden“
    fn port_rows(&mut self, ui: &mut egui::Ui, proto: &str) {
        const SQ: f32 = 28.0;
        let busy = self.link.connecting();
        let net_ok = proto == "grbl" || proto == "ruida";
        let net = net_ok && self.mui.port == NET;
        let selected = if proto == "k40" {
            k40_label(&self.tx, self.mui.k40_n, self.mui.k40_index)
        } else if net {
            self.tx.t("m.ruidaNet")
        } else if self.mui.port.is_empty() || self.mui.port == NET {
            self.tx.t(if self.mui.ports.is_empty() { "m.noPorts" } else { "rp.scanPorts" })
        } else {
            self.mui.ports.iter().find(|p| p.name == self.mui.port).map(port_label).unwrap_or_else(|| self.mui.port.clone())
        };
        let (mut rescan, mut find, mut usb, mut connect) = (false, false, false, false);
        let usb_btn = proto != "k40";
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let cw = ui.available_width() - (SQ + 4.0) * if usb_btn { 2.0 } else { 1.0 };
            rpsect::combo("m-port")
                .selected_text(rpsect::combo_text(selected))
                .width(cw)
                .show_ui(ui, |ui| {
                    if proto == "k40" {
                        for i in 0..self.mui.k40_n.max(1) {
                            ui.selectable_value(&mut self.mui.k40_index, i, k40_label(&self.tx, self.mui.k40_n, i));
                        }
                        return;
                    }
                    for p in &self.mui.ports {
                        ui.selectable_value(&mut self.mui.port, p.name.clone(), port_label(p));
                    }
                    if net_ok {
                        ui.selectable_value(&mut self.mui.port, NET.to_string(), self.tx.t("m.ruidaNet"));
                    }
                })
                .response
                .on_hover_text(self.tx.t("m.portTip"));
            rescan = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(SQ, rpsect::FIELD_H)), Some("search"), "", !busy).on_hover_text(self.tx.t("m.scanTip")).clicked();
            if usb_btn {
                usb = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(SQ, rpsect::FIELD_H)), Some("compass"), "", !busy).on_hover_text(self.tx.t("usb.findTip")).clicked();
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            // 📡 bei GRBL und Ruida immer, auch wenn ein USB-Port gewählt ist: ein Klick schaltet auf Netzwerk um (net_find)
            let ant = net_ok;
            let field = net || !matches!(proto, "ruida" | "k40");
            let full = ui.available_width() - if ant { SQ + 4.0 } else { 0.0 };
            let half = if field { (full - 4.0) / 2.0 } else { full };
            if net {
                let (buf, hint, tip) = if proto == "ruida" { (&mut self.mui.ruida_ip, "192.168.1.100", "m.ruidaIpTip") } else { (&mut self.mui.ip, "192.168.4.1", "m.netIpTip") };
                ui.add(rpsect::text_w(buf, half - 12.0).hint_text(hint)).on_hover_text(self.tx.t(tip));
            }
            if ant {
                let idle = self.mui.net.is_none() && !busy;
                find = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(SQ, rpsect::FIELD_H)), Some("antenna"), "", idle).on_hover_text(self.tx.t("net.findTip")).clicked();
            }
            // Ruida über USB: 115200 Baud fest (serial.rs)
            if field && !net {
                rpsect::combo("m-baud")
                    .selected_text(rpsect::combo_text(format!("{} Baud", self.mui.baud)))
                    .width(half)
                    .show_ui(ui, |ui| {
                        for b in BAUDS {
                            ui.selectable_value(&mut self.mui.baud, b, format!("{b} Baud"));
                        }
                    })
                    .response
                    .on_hover_text(self.tx.t("m.baudTip"));
            }
            let label = self.tx.t("rp.connect");
            connect = theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(ui.available_width(), rpsect::FIELD_H)), Some("plug"), &label, !busy).clicked();
        });
        if rescan {
            self.scan_ports();
        }
        if find {
            self.net_find(None);
        }
        if usb {
            self.usb_open();
        }
        if connect {
            self.connect(ui.ctx().clone());
        }
    }

    pub(crate) fn note_untested(&self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let g = ui.painter().layout(self.tx.t("nat.machUntested"), theme::font(9.8, W::Regular), WARNING, w - 20.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, g.size().y + 16.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 7, WARNING.gamma_multiply(0.08));
        p.rect_stroke(r, 7, Stroke::new(1.0, WARNING.gamma_multiply(0.5)), StrokeKind::Inside);
        p.galley(pos2(r.min.x + 10.0, r.min.y + 8.0), g, WARNING);
    }

    /// Verbinden wie connect_click der App, je nach Protokoll der gewählten Maschine
    pub(crate) fn connect(&mut self, ctx: egui::Context) {
        let c2 = ctx.clone();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(move || c2.request_repaint());
        self.mui.jog_end = None;
        let proto = self.saved_proto();
        // schon mit einer Maschine im Hintergrund verbunden (prepare_slot in lib.rs): nie zweimal dieselbe
        let want = match proto {
            "k40" => Some(format!("k40:{}", self.mui.k40_index)),
            "ruida" if self.mui.port == NET => Some(self.mui.ruida_ip.trim().to_string()),
            "ruida" => Some(self.mui.port.clone()),
            _ => self.mui.target(),
        };
        if want.is_some_and(|w| self.bg_taken(&w)) {
            self.log(format!("[{}] {}.", self.tx.t("ms.title"), self.tx.t("m.why.already-connected")));
            return;
        }
        let fail = |app: &mut App, port: &str, e: String| {
            let line = if e == "already-connected" { format!("[{}] {}.", app.tx.t("ms.title"), app.tx.t("m.why.already-connected")) } else { app.tx.tv("m.connectFailed", &[("port", port.to_string()), ("e", e)]) };
            app.log(line);
        };
        match proto {
            "k40" => {
                self.log(self.tx.t("m.connectingK40"));
                let o = self.conn_opts_now().unwrap_or_else(|| protos::conn_opts(self.project.bed, None, 1000.0));
                if let Err(e) = self.link.connect_k40(self.mui.k40_index, &o, repaint) {
                    fail(self, "K40 USB", e);
                }
            }
            "ruida" => {
                let net = self.mui.port == NET;
                let target = if net { self.mui.ruida_ip.trim().to_string() } else { self.mui.port.clone() };
                if target.is_empty() {
                    self.log(self.tx.t(if net { "m.ruidaNoIp" } else { "m.choosePort" }));
                    return;
                }
                self.log(self.tx.tv("m.connectingRuida", &[("target", target.clone())]));
                let o = self.conn_opts_now().unwrap_or_else(|| protos::conn_opts(self.project.bed, None, 1000.0));
                if let Err(e) = self.link.connect_ruida(&target, &o, repaint) {
                    fail(self, &target, e);
                    self.log(self.tx.t("m.ruidaConnectHelp"));
                }
            }
            _ => {
                let Some(target) = self.mui.target().filter(|t| proto == "grbl" || !t.starts_with("tcp://")) else {
                    let k = if self.mui.port == NET && proto == "grbl" { "m.ruidaNoIp" } else { "m.choosePort" };
                    self.log(self.tx.t(k));
                    return;
                };
                self.log(self.tx.tv("m.connecting", &[("port", target.clone()), ("baud", self.mui.baud.to_string())]));
                let r = if proto == "marlin" {
                    let laser = self.mset.saved.as_ref().and_then(|s| s.get("kind")).and_then(Value::as_str) == Some("laser");
                    self.link.connect_marlin(&target, self.mui.baud, laser, repaint)
                } else {
                    // Netz: kann einige Sekunden dauern (serial.rs probiert Port 23, dann 8080)
                    self.link.connect(&target, self.mui.baud, repaint)
                };
                if let Err(e) = r {
                    fail(self, &target, e);
                    // Netzwerk-Maschine nicht erreichbar: oft hat der Router ihr eine neue Adresse gegeben → suchen
                    if let Some(old) = target.strip_prefix("tcp://").filter(|_| proto == "grbl") {
                        self.log(self.tx.t("net.autoSearch"));
                        self.net_find(Some(old.to_string()));
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ 📡 Netzwerk-Suche

    /// Suche starten (find_devices in connw.rs); `auto` = alte Adresse bei der Neu-Suche nach „nicht erreichbar“
    fn net_find(&mut self, auto: Option<String>) {
        if self.mui.net.is_some() || self.link.connected() {
            return;
        }
        if auto.is_none() {
            self.mui.port = NET.to_string();
            self.log(self.tx.t("net.searching"));
        }
        let last = self.mui.ip.clone();
        let hints = connfind::hints(&self.mui.ip, &last, &self.mui.found);
        let busy: Vec<String> = self.all_taken().into_iter().filter(|t| t.starts_with("tcp://")).collect();
        self.mui.net_list = None;
        self.mui.net = Some((connfind::start_net(hints, busy), auto));
    }

    /// Antwort der Suche abholen (jedes Bild)
    fn net_poll(&mut self, ctx: &egui::Context) {
        let Some((rx, auto)) = self.mui.net.as_ref() else { return };
        let (own, devs) = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.mui.net = None;
                return;
            }
        };
        let auto = auto.clone();
        self.mui.net = None;
        let before = self.mui.found.clone();
        if let Some(m) = connfind::remember_found(&devs, &before) {
            self.mui.found = m;
        }
        let grbl = connfind::grbl_of(&devs);
        match auto {
            Some(old) => match connfind::auto_pick(&devs, &old, &before) {
                Ok(d) => {
                    self.mui.ip = d.addr();
                    self.log(self.tx.tv("net.autoFound", &[("addr", d.addr())]));
                    if !self.link.connected() && !self.link.connecting() && self.saved_proto() == "grbl" {
                        self.connect(ctx.clone());
                    }
                }
                Err(k) => {
                    self.log(self.tx.t(k));
                    if !grbl.is_empty() {
                        self.mui.net_list = Some((own, devs));
                    }
                }
            },
            None => {
                self.log(self.tx.tv("net.log", &[("n", devs.len().to_string()), ("g", grbl.len().to_string())]));
                // genau eine Maschine gefunden: gleich eintragen (Liste bleibt zum Nachsehen offen)
                if self.saved_proto() == "ruida" {
                    if let [d] = connfind::ruida_of(&devs)[..] {
                        self.mui.ruida_ip = d.ip.clone();
                    }
                } else if grbl.len() == 1 {
                    self.mui.ip = grbl[0].addr();
                }
                self.mui.net_list = Some((own, devs));
            }
        }
    }

    /// Liste der Funde (net_find in src-wasm/connlist.rs); „Nehmen“ trägt die Adresse ein
    fn net_list_ui(&mut self, ui: &mut egui::Ui) {
        if self.mui.net.is_some() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(12.0));
                ui.label(egui::RichText::new(self.tx.t("net.searching")).font(theme::font(9.4, W::Regular)).color(MUTED));
            });
            return;
        }
        let Some((own, devs)) = self.mui.net_list.clone() else { return };
        let n = devs.len().to_string();
        let head = if own.is_empty() { self.tx.tv("net.found", &[("n", n)]) } else { self.tx.tv("net.foundIn", &[("net", connfind::own_net(&own)), ("n", n)]) };
        let mut close = false;
        let mut pick: Option<connfind::NetDev> = None;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(head).font(theme::font(9.8, W::Semi)).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(22.0, 20.0)), Some("xmark"), "", true).on_hover_text(self.tx.t("upd.close")).clicked() {
                    close = true;
                }
            });
        });
        if crate::connhelp::look_alike(&devs) {
            rpsect::hint(ui, &self.tx.t("net.dupHint"), WARNING);
        }
        if devs.is_empty() {
            ui.label(egui::RichText::new(self.tx.t("net.none")).font(theme::font(9.2, W::Regular)).color(MUTED));
        }
        let w = ui.available_width();
        for d in &devs {
            let busy = d.kind == "connected";
            let label = connfind::dev_label(d).unwrap_or_else(|k| self.tx.t(k));
            let hint = connfind::port_hint(d.port);
            let own_name = !d.host.is_empty() && !crate::wifiplan::is_default_host(&d.host);
            let addr = if own_name { format!("{} ({})", d.host, d.addr()) } else { d.addr() };
            let sub = if hint.is_empty() { label } else { format!("{label} · {hint}") };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.vertical(|ui| {
                    ui.set_width(w - 90.0);
                    ui.label(egui::RichText::new(addr).font(theme::font(9.8, W::Bold)).color(if d.kind == "grbl" || d.kind == "ruida" { SUCCESS } else { TEXT }));
                    ui.label(egui::RichText::new(sub).font(theme::font(8.8, W::Regular)).color(MUTED));
                });
                let t = self.tx.t(if busy { "net.connectedShort" } else { "net.use" });
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(80.0, 22.0)), None, &t, !busy).clicked() {
                    pick = Some(d.clone());
                }
            });
        }
        if let Some(d) = pick {
            self.mui.port = NET.to_string();
            self.mui.net_list = None;
            let ruida = d.kind == "ruida";
            let addr = if ruida { d.ip.clone() } else { d.addr() };
            *(if ruida { &mut self.mui.ruida_ip } else { &mut self.mui.ip }) = addr.clone();
            if connfind::fits(&d, self.saved_proto()) {
                self.log(self.tx.tv("net.picked", &[("addr", addr)]));
            } else {
                // andere Steuerung als die gewählte Maschine: nie mit dem falschen Protokoll verbinden und nie von
                // selbst umstellen (Arbeitsraum, Nullpunkt, S-Wert) – Maschine wählen lassen
                self.log(self.tx.tv(if ruida { "net.isRuida" } else { "net.isGrbl" }, &[("addr", addr)]));
                self.mw_open(false);
            }
        }
        if close {
            self.mui.net_list = None;
        }
    }

    // ------------------------------------------------------------------ USB-Suche (src-ui/port.rs, porth.rs)

    fn usb_open(&mut self) {
        if self.saved_proto() == "marlin" {
            self.log(self.tx.t("usb.grblOnly"));
            return;
        }
        if self.link.has_job() || self.link.job.is_some() || self.slots.any_job() {
            self.log(self.tx.t("usb.jobRunning"));
            return;
        }
        if self.saved_proto() == "ruida" {
            // Ruida am USB-Kabel: nur Anschlüsse auflisten (FTDI zuerst) – an eine Ruida wird kein „?“ geschickt
            self.scan_ports();
            match self.mui.ports.iter().find(|p| p.chip == "FTDI").or(self.mui.ports.first()).map(|p| p.name.clone()) {
                Some(p) => {
                    self.mui.port = p.clone();
                    self.log(self.tx.tv("usb.ruidaFound", &[("port", p)]));
                }
                None => self.log(self.tx.t("usb.ruidaNone")),
            }
            return;
        }
        self.mui.usb_open = true;
    }

    /// Fenster der USB-Suche: Hinweis, Suchen/Abbrechen, Funde mit „Verbinden“
    pub(crate) fn usb_window(&mut self, ctx: &egui::Context) {
        if !self.mui.usb_open {
            return;
        }
        let running = self.mui.usb.is_some();
        let (mut open, mut start, mut cancel, mut use_hit) = (true, false, false, None);
        crate::theme::window(self.tx.t("usb.title")).id(egui::Id::unique("usb-find")).collapsible(false).resizable(false).default_width(380.0).open(&mut open).show(ctx, |ui| {
            ui.label(egui::RichText::new(self.tx.t("usb.warn")).font(theme::font(9.6, W::Regular)).color(WARNING));
            ui.add_space(6.0);
            for (i, h) in self.mui.usb_hits.iter().enumerate() {
                let fw = if h.firmware.is_empty() { String::new() } else { format!(" · {}", h.firmware) };
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{} · {} Baud{fw}", h.port, h.baud)).font(theme::font(9.8, W::Semi)).color(TEXT));
                    let ok = !running && !self.link.connected();
                    if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(90.0, 22.0)), None, &self.tx.t("usb.use"), ok).clicked() {
                        use_hit = Some(i);
                    }
                });
            }
            if !self.mui.usb_status.is_empty() {
                ui.label(egui::RichText::new(&self.mui.usb_status).font(theme::font(9.4, W::Regular)).color(MUTED));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::text_button(ui, &mut self.icons, Btn::Primary, Slot::Flow(vec2(140.0, 24.0)), Some("search"), &self.tx.t("usb.start"), !running).clicked() {
                    start = true;
                }
                let t = self.tx.t(if running { "usb.cancel" } else { "usb.close" });
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(100.0, 24.0)), None, &t, true).clicked() {
                    cancel = true;
                }
            });
        });
        if start {
            self.usb_start();
        }
        if cancel && running {
            if let Some(s) = &self.mui.usb {
                s.cancel.store(true, Ordering::SeqCst);
            }
        } else if cancel || !open {
            // Schließen während der Suche bricht sie ab
            if let Some(s) = self.mui.usb.take() {
                s.cancel.store(true, Ordering::SeqCst);
            }
            self.mui.usb_open = false;
        }
        if let Some(i) = use_hit {
            if let Some(h) = self.mui.usb_hits.get(i).cloned() {
                self.mui.usb_open = false;
                self.mui.port = h.port;
                if BAUDS.contains(&h.baud) {
                    self.mui.baud = h.baud;
                }
                self.connect(ctx.clone());
            }
        }
    }

    fn usb_start(&mut self) {
        if self.link.has_job() || self.link.job.is_some() || self.slots.any_job() {
            self.mui.usb_status = self.tx.t("usb.jobRunning");
            return;
        }
        // lib.rs: läuft auf irgendeiner Verbindung ein Job – Ruida/K40 zählen immer so
        self.mui.usb_job.store(matches!(self.link.protocol(), "ruida" | "k40") || self.slots.blocks_usb_scan(), Ordering::SeqCst);
        let taken: Vec<String> = self.all_taken();
        self.mui.usb_hits.clear();
        self.mui.usb_status = self.tx.t("usb.searching");
        self.mui.usb = Some(connfind::start_usb(connfind::RealPorts, BAUDS.to_vec(), taken, self.mui.usb_job.clone()));
    }

    /// Meldungen der USB-Suche abholen (jedes Bild)
    fn usb_poll(&mut self, ctx: &egui::Context) {
        let job = self.link.has_job() || self.link.job.is_some() || matches!(self.link.protocol(), "ruida" | "k40") || self.slots.blocks_usb_scan();
        self.mui.usb_job.store(job, Ordering::SeqCst);
        let Some(scan) = self.mui.usb.as_ref() else { return };
        let mut done = None;
        while let Ok(e) = scan.rx.try_recv() {
            match e {
                UsbEv::Trying { port, i, n, skipped } => {
                    let k = if skipped { "usb.skip" } else { "usb.trying" };
                    self.mui.usb_status = self.tx.tv(k, &[("port", port), ("i", (i + 1).to_string()), ("n", n.to_string())]);
                }
                UsbEv::Found(f) => self.mui.usb_hits.push(f),
                UsbEv::Done(r) => done = Some(r),
            }
        }
        let Some(r) = done else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            return;
        };
        self.mui.usb = None;
        let text = match r {
            Ok(f) if !f.is_empty() => self.tx.tv("usb.foundN", &[("n", f.len().to_string())]),
            Ok(_) => self.tx.t("usb.none"),
            Err(e) => {
                let k = format!("usb.err.{e}");
                if self.tx.has_key(&k) { self.tx.t(&k) } else { self.tx.tv("usb.failed", &[("e", e)]) }
            }
        };
        self.mui.usb_status = text.clone();
        self.log(text);
    }

    /// Maschine → Fahren
    pub fn machine_move_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.tx.t("rp.jog");
        rpsect::show(ui, "rp.jog", &t, false, |ui| {
            // Die Pfeile gibt es immer nur einmal (tracewin.rs)
            if self.ex.trace.is_some() {
                ui.add(egui::Label::new(self.tx.t("trc.jogThere")).wrap());
            } else {
                self.jog_body(ui);
            }
        });
        let t = self.tx.t("m.statusSection");
        rpsect::show(ui, "m.statusSection", &t, true, |ui| self.status_body(ui));
        // Nullpunkt der Drehbank bzw. Kamera am Nullpunkt (probetab.rs)
        self.machine_zero_parts(ui);
        // Rahmen abfahren, Auftrag hier starten, Einrichteblatt (jobtools.rs)
        self.position_job_section(ui);
        ui.add_space(8.0);
        self.note_untested(ui);
    }

    /// Fahren: Schritte, Pfeile, Tempo (connw.rs)
    pub(crate) fn jog_body(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let hold = self.mui.hold;
        // Ruida und K40: nur X und Y, keine Tastatur (not-ruida not-k40)
        let proto = self.proto_now();
        let only_xy = matches!(proto, "ruida" | "k40");
        // Schritte und eigene Schrittweite; im Haltemodus gilt keine (blass, wie in der App)
        let inch = crate::unitfld::inch();
        let steps = self.mui.steps(inch);
        let alpha = if hold { 0.4 } else { 1.0 };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let own = self.mui.own_step().is_some();
            for (v, label) in steps {
                if rpsect::chip(ui, label, !own && self.mui.step == v, alpha).clicked() {
                    self.mui.step = v;
                    self.mui.custom.clear();
                }
            }
            let hint = crate::unitfld::unit();
            let id = egui::Id::unique("m-step-custom");
            crate::unitfld::text_field(ui, id, &mut self.mui.custom, Some(crate::unitfld::Kind::Mm), |b| rpsect::field_w(b, 36.0).hint_text(hint).char_limit(12), true);
        });
        self.hold_toggle(ui);
        // Simulations-Seite: dort gehören die Pfeiltasten immer dem Abspieler, nie der Maschine (die Tasten fahren nur,
        // solange dieser Haken gezeichnet wird)
        if !only_xy && self.st.page != crate::shell::Page::Sim {
            self.keyjog_toggle(ui);
        }
        // Pfeile (3 × 3) und Z; im Haltemodus fährt ein Knopf, solange die Maus auf ihm gedrückt bleibt
        let mut jog: Option<[f64; 3]> = None;
        let mut held: Option<[f64; 3]> = None;
        use crate::press;
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            let side = if only_xy { 0.0 } else { 79.0 };
            let pad = 140.0f32.min(w - side);
            ui.add_space(((w - pad - side) / 2.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(pad);
                let cell = (pad - 8.0) / 3.0;
                let rows: [[(&str, [f64; 3]); 3]; 3] = [
                    [("↖", [-1.0, 1.0, 0.0]), ("Y+", [0.0, 1.0, 0.0]), ("↗", [1.0, 1.0, 0.0])],
                    [("X−", [-1.0, 0.0, 0.0]), ("■", [0.0; 3]), ("X+", [1.0, 0.0, 0.0])],
                    [("↙", [-1.0, -1.0, 0.0]), ("Y−", [0.0, -1.0, 0.0]), ("↘", [1.0, -1.0, 0.0])],
                ];
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (label, dir) in row {
                            if label == "■" {
                                let r = self.jog_key(ui, vec2(cell, 42.0), label, Key::Stop).on_hover_text(self.tx.t("m.jogStopTip"));
                                if press::now(&r) {
                                    cancel = true;
                                }
                            } else {
                                let r = self.jog_key(ui, vec2(cell, 42.0), label, Key::Arrow(TEXT));
                                if hold && press::held(&r) {
                                    held = Some(dir);
                                } else if !hold && press::tap(&r) {
                                    jog = Some(dir);
                                }
                            }
                        }
                    });
                }
            });
            if only_xy {
                return;
            }
            ui.add_space(14.0);
            let (line, _) = ui.allocate_exact_size(vec2(1.0, 134.0), Sense::hover());
            ui.painter().vline(line.center().x, egui::Rangef::new(line.center().y - 55.0, line.center().y + 55.0), Stroke::new(1.0, BORDER));
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.add_space(13.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                for (label, dir) in [("Z+", [0.0, 0.0, 1.0]), ("Z−", [0.0, 0.0, -1.0])] {
                    let r = self.jog_key(ui, vec2(50.0, 50.0), label, Key::Arrow(WARNING));
                    if hold && press::held(&r) {
                        held = Some(dir);
                    } else if !hold && press::tap(&r) {
                        jog = Some(dir);
                    }
                }
            });
        });
        self.hold_buttons(if hold { held } else { None }, ui.ctx());
        if cancel {
            self.jog_stop_click(ui.ctx());
        }
        if let Some(dir) = jog {
            self.jog(dir);
        }
        self.ext_axes(ui);
        // Tempo-Stufen und Regler
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (i, l) in LEVELS.iter().enumerate() {
                let t = self.tx.t(&format!("hj.{l}"));
                if rpsect::chip(ui, &t, self.mui.level == i, 1.0).on_hover_text(self.tx.t("hj.levelTip")).clicked() {
                    self.mui.level = i;
                }
            }
        });
        ui.horizontal(|ui| {
            let i = self.mui.level.min(2);
            rpsect::slider_look(ui, w - 92.0);
            let mut f = self.mui.feeds[i];
            if ui.add(egui::Slider::new(&mut f, FEED_MIN..=FEED_MAX).step_by(50.0).show_value(false).trailing_fill(true)).changed() {
                self.mui.feeds[i] = clamp_feed(f);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(crate::units::fmt_feed(self.mui.feeds[i], 0.0, inch)).font(theme::mono(9.36)).color(MUTED));
            });
        });
        // Bedienfeld mit großen Knöpfen (touchwin.rs)
        let t = self.tx.t("touch.open");
        if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 26.0)), Some("touchView"), &t, true).on_hover_text(self.tx.t("touch.openTip")).clicked() {
            self.touch_set(true, &ui.ctx().clone());
        }
    }

    /// Mitte des Pfeil-Felds: Fahrt sofort abbrechen
    pub(crate) fn jog_stop_click(&mut self, ctx: &egui::Context) {
        self.hold_release(ctx);
        // Referenzfahrt: der Jog-Abbruch (0x85) wirkt dort nicht – anhalten wie der große Stopp (Issue 24)
        if self.link.homing() {
            self.machine_stop();
        } else {
            match self.link.jog_cancel() {
                Ok(()) => self.log(self.tx.t("m.jogCancelled")),
                Err(e) => self.err_line(e),
            }
        }
        self.mui.jog_end = None;
    }

    /// Status & Position: Lage der Maschine, Eingänge, Knöpfe, Koordinatensystem
    pub(crate) fn status_body(&mut self, ui: &mut egui::Ui) {
        if let Some(m) = self.link.mpos {
            let t = self.tx.tv("m.mpos", &[("x", fmt_mm(m[0])), ("y", fmt_mm(m[1])), ("z", fmt_mm(m[2]))]);
            ui.label(egui::RichText::new(t).font(theme::mono(9.1)).color(MUTED));
        }
        // Vorschub und Spindel, solange sie fährt
        if let Some(t) = crate::connhelp::feed_line(&self.link.state, self.link.feed, self.link.spindle, crate::unitfld::inch()) {
            ui.label(egui::RichText::new(t).font(theme::mono(9.1)).color(MUTED));
        }
        // Alarm: Ursache und was zu tun ist
        if self.link.connected() && (self.link.alarm.is_some() || self.link.state.starts_with("Alarm")) {
            let (cause, help, extra) = crate::connhelp::alarm_box(self.link.alarm, self.link.firmware.as_deref().unwrap_or(""), &self.tx);
            rpsect::hint(ui, &format!("⚠ {cause}"), DANGER);
            rpsect::hint(ui, &crate::texts::plain(&help), TEXT);
            if let Some(x) = extra {
                rpsect::hint(ui, &crate::texts::plain(&x), MUTED);
            }
        }
        // Eingänge, Endschalter testen / M119 (pintab.rs)
        self.pin_section(ui);
        let proto = self.proto_now();
        let lathe = self.project.bed_mode(self.project.active) == "lathe";
        let mut clicked: Option<&str> = None;
        // (Kennung, Symbol, Text, Hinweis) – Symbole aus core/src/icons.rs statt der Emojis der App (die Schrift hat keine)
        let all = [
            ("unlock", "unlock", self.tx.t("m.unlock"), "m.unlockTip"),
            ("home", "home", self.tx.t("m.home"), "m.homeTip"),
            ("reset", "refresh", self.tx.t("m.reset"), "m.resetTip"),
            ("zeroXY", "target", "XY=0".into(), "m.zeroXYTip"),
            ("zeroZ", "triangleDown", "Z=0".into(), "m.zeroZTip"),
            ("gotoZero", "pin", "0,0".into(), "m.gotoZeroTip"),
        ];
        let shown: Vec<_> = all.into_iter().filter(|(id, ..)| button_shown(id, proto, lathe)).collect();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let gw = (ui.available_width() - 8.0) / 3.0;
            for row in shown.chunks(3) {
                ui.horizontal(|ui| {
                    for (id, icon, label, tip) in row {
                        let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(gw, 24.0)), Some(icon), label, true);
                        if r.on_hover_text(self.tx.t(tip)).clicked() {
                            clicked = Some(id);
                        }
                    }
                });
            }
            if button_shown("zeroHome", proto, lathe) {
                self.zero_home_button(ui);
            }
            if self.link.zero_undo.is_some() && self.link.is_grbl() {
                let w = ui.available_width();
                let r = theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(w, 24.0)), Some("refresh"), &self.tx.t("m.zeroUndo"), true);
                if r.on_hover_text(self.tx.t("m.zeroUndoTip")).clicked() {
                    clicked = Some("zeroUndo");
                }
            }
        });
        if let Some(id) = clicked {
            self.machine_button(id);
        }
        // .m-wcs: not-ruida not-k40 not-marlin
        if !matches!(proto, "ruida" | "k40" | "marlin") {
            self.wcs_line(ui);
        }
    }

    /// Knöpfe unter „Status & Position“ (wie src-ui/connw.rs)
    pub(crate) fn machine_button(&mut self, id: &str) {
        // neben Antasten, Werkzeugwechsel, Makro … fährt kein Knopf; Nullpunkt und „0,0“ nur im Stillstand (cmdgate.rs)
        if crate::cmdgate::button_moves(id) && self.link.connected() {
            if let Some(t) = self.busy_text() {
                self.log(t);
                return;
            }
            if self.link.is_grbl() && !crate::cmdgate::button_state_ok(id, &self.link.state) {
                let s = self.state_text();
                self.log(self.tx.tv("m.jogNotIdle", &[("s", s)]));
                return;
            }
        }
        let r = match id {
            "unlock" => self.link.unlock().map(|_| self.log(self.tx.t("rel.start"))),
            "home" => self.link.send("$H").map(|_| self.log(self.tx.t("conn.homingStarted"))),
            "reset" => self.link.reset().map(|_| self.log("> Ctrl-X (Reset)".into())),
            "zeroXY" => {
                self.link.note_zero([true, true, false]);
                self.link.send("G10 L20 P0 X0 Y0")
            }
            "zeroZ" => {
                self.link.note_zero([false, false, true]);
                self.link.send("G10 L20 P0 Z0")
            }
            // alter Nullpunkt zurück: nur GRBL, im Stillstand, mit bekannter Lage – fährt nichts
            "zeroUndo" => match (self.link.zero_undo, self.link.mpos) {
                (Some(u), Some(m)) if self.link.is_grbl() => {
                    self.link.zero_undo = None;
                    let r = u.commands(m).iter().try_for_each(|l| self.link.send(l));
                    if r.is_ok() {
                        self.log(self.tx.t("m.zeroUndone"));
                    }
                    r
                }
                _ => Ok(()),
            },
            // erst Z hoch (falls Z unter 5 mm steht), dann XY auf 0 – Z fährt nie von selbst nach unten
            "gotoZero" => {
                let low = self.link.wpos.is_none_or(|p| p[2] < 5.0);
                let lines = crate::cmdgate::goto_zero_lines(low, self.link.is_grbl() && self.link.has_job(), self.mui.feed());
                lines.iter().try_for_each(|l| self.link.send(l))
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            self.err_line(e);
        }
    }

    /// ein Pfeil-Schritt: nur im Stand (oder beim Joggen), X/Y höchstens bis zum Bettrand
    pub(crate) fn jog(&mut self, dir: [f64; 3]) {
        if !self.link.connected() {
            self.log(self.tx.t("m.demoJog"));
            return;
        }
        // Antasten, Werkzeugwechsel, Makro …: kein Pfeil dazwischen
        if let Some(t) = self.busy_text() {
            self.log(t);
            return;
        }
        // während eines Jobs nur in seiner Pause, wenn die Steuerung steht (mach.rs)
        if let Err(e) = self.link.hand_ok() {
            self.err_line(e);
            return;
        }
        let st = head(&self.link.state).to_string();
        if st != "Idle" && st != "Jog" {
            let s = self.state_text();
            self.log(self.tx.tv("m.jogNotIdle", &[("s", s)]));
            return;
        }
        let want = dir.map(|d| d * self.mui.step_now());
        let from = if st == "Jog" { self.mui.jog_end.or(self.link.wpos) } else { self.link.wpos };
        let Some(from) = from else {
            // ohne gemeldete Lage keine Grenze möglich: nicht fahren
            self.log(self.tx.t("m.infoWaiting").replace("{port}", &self.link.target));
            return;
        };
        // Bett, und referenziert auch die Verfahrwege $130–$132 samt Z (steplimit.rs)
        let env = crate::steplimit::Env {
            settings: &self.link.settings,
            mpos: self.link.mpos,
            wpos: self.link.wpos,
            bed: self.project.bed,
            home_lost: self.link.home_lost(),
            unsure: self.link.firmware.as_deref().is_some_and(|f| f.starts_with("FluidNC")) && self.link.home_state() != mach::Home::Homed,
        };
        let crate::steplimit::Step { delta, notes } = crate::steplimit::limit(from, want, &env);
        for (k, v) in notes {
            self.log(self.tx.tv(k, &v));
        }
        let Some(line) = mach::jog_line(delta, self.mui.feed()) else { return };
        match self.link.send(&line) {
            Ok(()) => self.mui.jog_end = Some([from[0] + delta[0], from[1] + delta[1], from[2] + delta[2]]),
            Err(e) => {
                self.mui.jog_end = None;
                self.err_line(e);
            }
        }
    }

    /// Pfeil-Knopf (.btn-jog). Im Haltemodus gestrichelter Rand, gedrückt leuchtet er; die Mitte ist grün (#jog-home)
    fn jog_key(&mut self, ui: &mut egui::Ui, size: egui::Vec2, text: &str, key: Key) -> egui::Response {
        let (r, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
        // leuchtet genau so lange, wie gefahren wird
        let down = self.mui.hold && matches!(key, Key::Arrow(_)) && crate::press::held(&resp);
        let p = ui.painter();
        let fg = match key {
            Key::Stop => {
                let mut mesh = egui::Mesh::default();
                let (a, b) = (Color32::from_rgb(0x3d, 0xdb, 0xb0), Color32::from_rgb(0x26, 0xa0, 0x7a));
                // Verlauf von oben nach unten; die Ecken rundet je ein schmaler Streifen
                let m = Rect::from_min_max(pos2(r.min.x, r.min.y + 5.0), pos2(r.max.x, r.max.y - 5.0));
                p.rect_filled(Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + 10.0)), 5, a);
                p.rect_filled(Rect::from_min_max(pos2(r.min.x, r.max.y - 10.0), r.max), 5, b);
                for (q, c) in [(m.left_top(), a), (m.right_top(), a), (m.right_bottom(), b), (m.left_bottom(), b)] {
                    mesh.colored_vertex(q, c);
                }
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                p.add(egui::Shape::mesh(mesh));
                Color32::from_rgb(0x06, 0x28, 0x1c)
            }
            Key::Arrow(_) if down => {
                p.rect_filled(r, 5, ACCENT);
                Color32::WHITE
            }
            Key::Arrow(col) => {
                let hot = resp.hovered();
                p.rect_filled(r, 5, if hot { BG_INPUT } else { theme::BG_PANEL2 });
                let line = Stroke::new(1.0, if hot { ACCENT } else { BORDER });
                if self.mui.hold {
                    let e = r.shrink(0.5);
                    p.extend(egui::Shape::dashed_line(&[e.left_top(), e.right_top(), e.right_bottom(), e.left_bottom(), e.left_top()], line, 4.0, 3.0));
                } else {
                    p.rect_stroke(r, 5, line, StrokeKind::Inside);
                }
                col
            }
        };
        p.text(r.center(), Align2::CENTER_CENTER, text, theme::mono(11.5), fg);
        resp
    }

    /// Fortschritt des Jobs für die Job-Leiste (0 … 1)
    pub fn job_progress(&self) -> Option<f32> {
        if let Some(d) = &self.sg.demo {
            return Some(d.cur as f32 / d.total().max(1) as f32);
        }
        run::progress_share(self.runner.numbers(&self.link))
    }

    /// Zeile neben dem Schild in der Job-Leiste: geladener, laufender oder zuletzt beendeter Job
    pub fn job_line(&self) -> String {
        // Vorführung ohne Maschine: deutlich als solche
        if let Some(d) = &self.sg.demo {
            return format!("{} – {}", self.tx.t("nat.demo.badge"), run::progress_text(Some((d.cur, d.total(), d.paused)), &self.tx));
        }
        run::progress_text(self.runner.numbers(&self.link), &self.tx)
    }
}

/// Größe eines Rechtecks für das Zustands-Schild (Job-Leiste)
pub fn pill(ui: &egui::Ui, at: egui::Pos2, text: &str, color: Color32) -> Rect {
    let f = theme::font(10.14, W::Bold);
    let g = ui.painter().layout_no_wrap(text.to_string(), f.clone(), color);
    let r = Rect::from_min_size(at, vec2(g.size().x + 20.0, 20.0));
    ui.painter().rect_filled(r, 10, color.gamma_multiply(0.16));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, f, color);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texts::{Texts, LANGS};

    #[test]
    fn settings_survive_a_restart_and_bad_values_fall_back() {
        let mut m = MachUi::default();
        m.port = NET.into();
        m.ip = "192.168.4.1".into();
        m.baud = 250000;
        m.step = 10.0;
        m.level = 2;
        m.feeds = [100.0, 900.0, 4000.0];
        let back = MachUi::load(Some(m.to_json()));
        assert_eq!((back.port.as_str(), back.ip.as_str(), back.baud, back.step, back.level, back.feeds), (NET, "192.168.4.1", 250000, 10.0, 2, [100.0, 900.0, 4000.0]));
        assert_eq!(back.target().as_deref(), Some("tcp://192.168.4.1"));
        let bad = MachUi::load(Some(r#"{"baud":12,"step":7,"level":9,"feeds":[1,99999,"x"]}"#.into()));
        assert_eq!((bad.baud, bad.step, bad.level, bad.feeds), (115200, 1.0, 1, [50.0, 5000.0, 3000.0]));
        assert_eq!(MachUi::default().target(), None);
    }

    /// eigene Schrittweite und Zoll-Schritte wie connw.rs / units.ts
    #[test]
    fn jog_steps_like_the_app() {
        let mut m = MachUi { step: 10.0, ..Default::default() };
        assert_eq!(m.step_now(), 10.0);
        for (t, v) in [("2.5", 2.5), ("0.05", 0.05), ("3 mm", 3.0), ("0", 10.0), ("-4", 10.0), ("", 10.0), ("x", 10.0), ("Infinity", 10.0)] {
            m.custom = t.into();
            assert_eq!(m.step_now(), v, "{t}");
        }
        m.custom.clear();
        // Umschalten: nie ein größerer Sprung; zurück ebenso
        assert_eq!(m.steps(true)[2].1, "0.1");
        assert_eq!(m.step, 2.54);
        m.steps(false);
        assert_eq!(m.step, 1.0);
        m.step = 0.1;
        m.steps(true);
        assert_eq!(m.step, 0.0254);
        // die eigene Schrittweite wird nicht gemerkt, der Zoll-Schritt schon
        m.custom = "7".into();
        let back = MachUi::load(Some(m.to_json()));
        assert_eq!((back.step, back.custom.as_str()), (0.0254, ""));
    }

    #[test]
    fn status_buttons_per_protocol() {
        let shown = |p: &str, lathe| ["unlock", "home", "reset", "zeroXY", "zeroZ", "gotoZero", "zeroHome"].into_iter().filter(|b| button_shown(b, p, lathe)).collect::<Vec<_>>().join(" ");
        assert_eq!(shown("grbl", false), "unlock home reset zeroXY zeroZ gotoZero zeroHome");
        assert_eq!(shown("grbl", true), "unlock home reset zeroZ");
        assert_eq!(shown("marlin", false), "unlock home reset zeroXY zeroZ gotoZero");
        assert_eq!(shown("ruida", false), "home reset gotoZero");
        assert_eq!(shown("k40", false), "unlock home reset gotoZero");
    }

    #[test]
    fn machine_texts_exist_in_every_language() {
        let keys = [
            "rp.connection", "rp.scanPorts", "m.portTip", "m.scanTip", "m.baudTip", "rp.connect", "m.disconnect", "m.disconnected", "m.infoConnected", "m.infoWaiting",
            "m.noPorts", "m.ruidaNet", "m.netIpTip", "m.choosePort", "m.connecting", "rp.jog", "m.jogStopTip", "m.jogCancelled", "m.jogNotIdle", "hj.slow", "hj.medium",
            "hj.fast", "hj.levelTip", "m.statusSection", "m.mpos", "m.unlock", "m.unlockTip", "m.home", "m.homeTip", "m.reset", "m.resetTip", "m.zeroXYTip", "m.zeroZTip",
            "m.gotoZeroTip", "rel.start", "conn.homingStarted", "conn.connectFirst", "sp.jobRunning", "log.error", "jog.toEdge", "jog.atEdge", "m.stopping", "m.stopNoJob",
            "m.error", "m.jobError", "m.jobDone", "m.jobAborted", "m.lost", "grbl.errUnknown", "grbl.alarmUnknown", "m.reason.stopped", "m.reason.alarm", "m.reason.reset",
            "nat.machUntested", "m.state.Idle", "m.state.Run", "m.state.Hold", "m.state.Jog", "m.state.Alarm", "m.state.Home", "m.state.Door", "m.state.Check",
            "m.k40Usb", "m.k40NotFound", "m.k40Hint", "m.ruidaNetHint", "m.ruidaUsbHint", "m.netHint", "m.ruidaIpTip", "m.connectingK40", "m.connectingRuida",
            "m.ruidaNoIp", "m.ruidaConnectHelp", "m.connectFailed", "m.why.already-connected", "ms.title", "upd.close", "net.findTip", "net.searching", "net.log",
            "net.found", "net.foundIn", "net.none", "net.use", "net.connectedShort", "net.picked", "net.autoSearch", "net.autoFound", "net.autoMany", "net.autoNone",
            "usb.findTip", "usb.title", "usb.warn", "usb.use", "usb.start", "usb.cancel", "usb.close", "usb.searching", "usb.skip", "usb.trying", "usb.foundN",
            "usb.none", "usb.failed", "usb.grblOnly", "usb.jobRunning", "usb.err.job-running", "usb.err.scan-busy", "net.grblUnknown", "net.openPort",
        ];
        for (lang, _) in LANGS {
            let tx = Texts::new(lang);
            for k in keys {
                assert!(tx.has(k), "{lang}: {k} fehlt");
            }
        }
    }

    #[test]
    fn state_colors() {
        assert_eq!(state_color("Idle"), SUCCESS);
        assert_eq!(state_color("Hold:0"), WARNING);
        assert_eq!(state_color("Alarm:1"), DANGER);
        assert_eq!(state_color(""), MUTED);
    }
}
