//! MEHRERE MASCHINEN GLEICHZEITIG – wie `selectMachine` / `newMachineSlot` in src/machine.ts, die Maschinen-Liste in
//! src-wasm/connlist.rs und `MACHINES` / `close_slots` in core/src/lib.rs.
//!
//! Aufbau: Das Programm kennt weiter genau EINE ausgewählte Maschine – sie steht in den Feldern, die es immer gab (`link`,
//! `runner`, `tc` …). Jede weitere wartet als ganzer Platz (`Mach`) in `Slots::bg`. Auswählen tauscht die Plätze, sonst
//! nichts. So kann kein Knopf eine Maschine im Hintergrund erreichen: er kennt nur `link`.
//!
//! SICHERHEIT (.claude/skills/machine-safety):
//! - Auswählen schickt nichts und startet nichts. Offene Fragen, gedrückte Gamepad-Knöpfe, noch nicht geschickte Regler und
//!   Makros nach einem Ereignis galten der alten Maschine und verfallen; nie gelten sie der neuen.
//! - Was das Fenster selbst fährt (Antasten, Werkzeugwechsel, Makro, Rahmen, Test-Schuss …), kann nicht im Hintergrund
//!   weitergehen: solange geht kein Wechsel (`Hold`), und die Konsole sagt, warum.
//! - Ein Job im Hintergrund läuft weiter (ihn sendet der Faden seiner Verbindung) und hat seinen eigenen Stopp in der Liste,
//!   unter der Job-Leiste und auf allen Seiten. Hält er an einem Werkzeugwechsel, bleibt er stehen, bis man die Maschine
//!   auswählt und dort klickt (tctab.rs `held`).
//! - Derselbe Anschluss nie zweimal (`same_target`).
//! - Beenden mit arbeitender Maschine fragt; alle bekommen den Halt zur selben Zeit.
//! NICHT an echten Maschinen ausprobiert.
use crate::mach::{JobState, Link};
use crate::machtab::ConnForm;
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, ACCENT, BORDER, MUTED, TEXT, WARNING, W};
use crate::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind};
use serde_json::Value;
use std::net::IpAddr;

type MapState = (Option<crate::hmap::Map>, bool);

/// Alles, was zu genau einer Maschine gehört, solange sie nicht ausgewählt ist
#[derive(Default)]
pub struct Mach {
    /// „Maschine n“ – bleibt ihr, solange es den Platz gibt
    pub n: usize,
    pub link: Link,
    runner: crate::run::Runner,
    sg: crate::startgate::StartUi,
    tc: crate::tctab::TcUi,
    pins: crate::pintab::PinUi,
    sp: crate::setpage::SetPage,
    wf: crate::wifipage::WifiPage,
    probe: crate::probetab::ProbeMach,
    /// liest gerade das Koordinatensystem dieser Maschine (nach ihrem Jobende)
    wcs: Option<crate::probetab::WcsJob>,
    mac: crate::macrotab::MacMach,
    sp_on: &'static str,
    form: ConnForm,
    /// Art und gemerkte Maschine (Profil: Bett, Laser-Werte, Protokoll)
    mode: String,
    saved: Option<Value>,
    /// Höhenkarte und ob sie gilt; None = für diese Maschine gibt es noch keine
    map: Option<MapState>,
    /// Zweiseitig: Seite des geladenen Jobs
    two: Option<(u64, &'static str)>,
    /// der Hinweis „wartet auf den Werkzeugwechsel“ steht schon in der Konsole
    tool_said: bool,
}

/// Was aus dem Hintergrund zu tun ist
#[derive(Default, Debug)]
pub struct Tick {
    pub lines: Vec<String>,
    /// Plasma-Einstiche eines eben beendeten Jobs
    pub pierces: Option<f64>,
}

impl Mach {
    /// ein neuer Platz; `serial` gibt es nie zweimal (Job-Kennungen)
    pub fn new(n: usize, serial: u64) -> Self {
        let mut m = Mach { n, runner: crate::run::Runner::for_slot(serial), ..Mach::default() };
        m.link.id = link_id(n);
        m
    }

    /// zum Mitzählen der Laufzeit (upkeepwin.rs): Nummer, Verbindung, Auftrag, Art, gemerkte Maschine
    pub fn watch(&self) -> (usize, &Link, &crate::run::Runner, &str, Option<&Value>) {
        (self.n, &self.link, &self.runner, &self.mode, self.saved.as_ref())
    }

    /// Meldungen abholen. Kein Werkzeugwechsel, kein Makro, keine Fahrt. Geschickt wird höchstens der Abgleich des
    /// Koordinatensystems nach dem Job ($G), und nur an diese Maschine
    fn tick(&mut self, tx: &Texts) -> Tick {
        let had_done = self.link.last_done.is_some();
        let mut lines: Vec<String> = self.link.poll(tx).into_iter().filter(|l| !l.is_empty()).collect();
        if let Some((rx, h)) = &self.wcs {
            let fin = h.is_finished();
            lines.extend(rx.try_iter());
            if let (true, Some((_, h))) = (fin, if fin { self.wcs.take() } else { None }) {
                self.probe.wcs_done(h.join().unwrap_or(false));
            }
        } else {
            self.wcs = self.probe.wcs_background(&self.link, &tx.lang);
        }
        let waits = self.tool_waits();
        if waits && !self.tool_said {
            lines.push(tx.t("nat.slots.toolLog"));
        }
        self.tool_said = waits;
        let pierces = match (had_done, self.link.last_done) {
            (false, Some((a, t))) => crate::a11b::pierces_of(&self.runner, a, t),
            _ => None,
        };
        let head = format!("[{}] ", tx.tv("ms.machineN", &[("n", self.n.to_string())]));
        Tick { lines: lines.into_iter().map(|l| format!("{head}{l}")).collect(), pierces }
    }

    /// Job steht an einem Werkzeugwechsel (oder Nachmessen) und wartet auf das Auswählen
    fn tool_waits(&self) -> bool {
        self.link.tool_change.as_ref().is_some_and(|(note, _, m6)| crate::tctab::needs_hold(note, *m6))
    }

    /// Platz behalten? Verbunden – oder getrennt mit geladenem Job (zum Fortsetzen nach einem Abriss)
    fn keep(&self) -> bool {
        self.link.connected() || self.runner.job.is_some()
    }
}

/// Kennung für die Handy-Ansicht: die erste wie immer
fn link_id(n: usize) -> String {
    if n <= 1 { crate::phonewin::ID.into() } else { format!("{}{n}", crate::phonewin::ID) }
}

pub struct Slots {
    /// Nummer der ausgewählten Maschine
    pub n: usize,
    /// die anderen, nach Nummer
    pub bg: Vec<Mach>,
    serial: u64,
    /// Bild, in dem die Zeilen unter der Job-Leiste gezeichnet wurden (sonst zeigt sie slots_frame)
    strip_pass: Option<u64>,
    quit_ask: Option<bool>,
    /// „Anhalten und beenden“ ist bestätigt
    quit_ok: bool,
}

impl Default for Slots {
    fn default() -> Self {
        Slots { n: 1, bg: vec![], serial: 0, strip_pass: None, quit_ask: None, quit_ok: false }
    }
}

impl Slots {
    /// die Frage nach den laufenden Maschinen steht offen (projsafe.rs fragt erst danach)
    pub fn asking_to_quit(&self) -> bool {
        self.quit_ask.is_some()
    }
    /// doch nicht beendet (Speichern-Frage abgebrochen): beim nächsten Schließen wird wieder gefragt
    pub fn quit_cancelled(&mut self) {
        (self.quit_ask, self.quit_ok) = (None, false);
    }
    pub fn any_connected(&self) -> bool {
        self.bg.iter().any(|m| m.link.connected())
    }
    pub fn any_job(&self) -> bool {
        self.bg.iter().any(|m| m.link.has_job() || m.link.job.is_some())
    }
    pub fn any_working(&self) -> bool {
        self.bg.iter().any(|m| m.link.working())
    }
    /// USB-Suche: während eines Jobs keine Frage an andere Anschlüsse; Ruida/K40 zählen immer so (lib.rs)
    pub fn blocks_usb_scan(&self) -> bool {
        self.any_job() || self.bg.iter().any(|m| matches!(m.link.protocol(), "ruida" | "k40"))
    }
    /// kleinste freie Nummer
    fn free_n(&self) -> usize {
        (1..).find(|k| *k != self.n && self.bg.iter().all(|m| m.n != *k)).unwrap_or(1)
    }
}

// ------------------------------------------------------------------ Entscheidungen

/// Warum gerade nicht gewechselt werden darf: was das FENSTER an der ausgewählten Maschine tut. Ein Job ist kein
/// Hindernis – ihn sendet der Faden der Verbindung
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hold {
    pub tool: bool,
    pub probe: bool,
    /// Makro, Rahmen, Test-Schuss
    pub macros: bool,
    /// Einstellungen werden gelesen oder geschrieben
    pub settings: bool,
    /// Start-Vorbereitung, SD-Karte, Prüf-Lauf, Verbinden, WLAN, Flashen, Endschalter-Test, gehaltenes Fahren
    pub other: bool,
}

impl Hold {
    pub fn why(&self) -> Option<&'static str> {
        if self.tool {
            Some("tc.noSwitch")
        } else if self.probe {
            Some("pr.running")
        } else if self.macros {
            Some("macro.block.busy")
        } else if self.settings {
            Some("nat.busy.settings")
        } else if self.other {
            Some("nat.slots.busy")
        } else {
            None
        }
    }
}

/// Anschluss zerlegt: Netz (Rechner, Port) oder USB
#[derive(Debug, PartialEq)]
enum Target {
    Net(String, Option<u16>),
    Port(String),
}

fn parse_target(t: &str) -> Target {
    let t = t.trim();
    let (net, a) = match t.strip_prefix("tcp://") {
        Some(a) => (true, a),
        // Ruida: nackte IP-Adresse; alles andere ist ein Port des Rechners
        None => (!crate::protos::ruida_is_port(t) && !t.starts_with("k40:") && !t.starts_with("usb:") && (t.contains('.') || t.parse::<IpAddr>().is_ok()), t),
    };
    if !net {
        // am Mac gibt es jeden Port zweimal: /dev/cu.X und /dev/tty.X; COM3 = com3
        return Target::Port(t.replacen("/dev/tty.", "/dev/cu.", 1).to_lowercase());
    }
    let a = a.trim_end_matches('/').to_lowercase();
    let (host, port) = match a.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((h, p)) => (h.to_string(), p.strip_prefix(':').and_then(|p| p.parse().ok())),
        None => match a.split_once(':') {
            Some((h, p)) if !p.contains(':') => (h.to_string(), p.parse().ok()),
            _ => (a, None),
        },
    };
    Target::Net(host.trim_end_matches('.').to_string(), port)
}

/// Sind zwei Ziele derselbe Anschluss? Netz: gleicher Rechner (auch Name und Adresse derselben Maschine, `resolve`) und
/// gleicher Port – ohne Port probiert serial.rs mehrere, dann zählt schon der Rechner
pub fn same_target(a: &str, b: &str, resolve: &dyn Fn(&str) -> Vec<IpAddr>) -> bool {
    match (parse_target(a), parse_target(b)) {
        (Target::Port(a), Target::Port(b)) => !a.is_empty() && a == b,
        (Target::Net(ha, pa), Target::Net(hb, pb)) => {
            if pa.is_some() && pb.is_some() && pa != pb {
                return false;
            }
            ha == hb || {
                let (x, y) = (resolve(&ha), resolve(&hb));
                x.iter().any(|i| y.contains(i))
            }
        }
        _ => false,
    }
}

fn resolve(host: &str) -> Vec<IpAddr> {
    if let Ok(ip) = host.parse() {
        return vec![ip];
    }
    std::net::ToSocketAddrs::to_socket_addrs(&(host, 23)).map(|l| l.map(|a| a.ip()).collect()).unwrap_or_default()
}

// ------------------------------------------------------------------ Anzeige

/// Eine Zeile der Liste
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub n: usize,
    pub selected: bool,
    pub connected: bool,
    pub title: String,
    pub sub: String,
    pub dot: Color32,
    /// Prozent des Jobs, angehalten?
    pub job: Option<(i64, bool)>,
    /// braucht einen Stopp
    pub working: bool,
    pub tool: bool,
}

/// Farbe des Punkts (.m-slot-dot)
fn dot_color(connected: bool, state: &str) -> Color32 {
    let c = |r, g, b| Color32::from_rgb(r, g, b);
    match state.split(':').next().unwrap_or("") {
        _ if !connected => c(0x55, 0x55, 0x55),
        "" | "Idle" => c(0x34, 0xd1, 0x7b),
        "Run" | "Jog" | "Home" => c(0x4a, 0xa3, 0xff),
        "Hold" | "Door" | "Check" | "Sleep" => c(0xf0, 0xb4, 0x29),
        "Alarm" => c(0xff, 0x5a, 0x5a),
        _ => c(0x55, 0x55, 0x55),
    }
}

/// Port kurz (short_port in src-wasm/connlist.rs)
fn short_port(p: &str) -> String {
    let p = p.strip_prefix("tcp://").unwrap_or(p);
    let Some(r) = p.strip_prefix("/dev/") else { return p.to_string() };
    r.strip_prefix("cu.").or_else(|| r.strip_prefix("tty").map(|x| x.strip_prefix('.').unwrap_or(x))).unwrap_or(r).to_string()
}

fn percent(j: &JobState) -> i64 {
    if j.total == 0 { 0 } else { crate::jsmath::js_round(j.acked as f64 / j.total as f64 * 100.0) as i64 }
}

fn row_of(link: &Link, n: usize, mode: &str, selected: bool, tool: bool, tx: &Texts) -> Row {
    let connected = link.connected();
    // Namen kommen vom Board: kurz, ohne Steuerzeichen, reiner Text
    let clean = |s: &str| -> String { s.chars().filter(|c| !c.is_control()).take(60).collect() };
    let sub = if connected {
        let who = [link.info.host.as_str(), link.info.name.as_str(), link.firmware.as_deref().unwrap_or("")].into_iter().find(|s| !s.is_empty()).unwrap_or("");
        [clean(who), clean(&short_port(&link.target))].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    } else {
        tx.t("ms.notConnected")
    };
    Row {
        n,
        selected,
        connected,
        title: format!("{} · {}", tx.tv("ms.machineN", &[("n", n.to_string())]), tx.t(&format!("mode.{mode}"))),
        sub,
        dot: dot_color(connected, &link.state),
        job: link.job.as_ref().filter(|_| connected).map(|j| (percent(j), j.paused)),
        working: link.working(),
        tool,
    }
}

/// „43 %“, angehalten mit Zeichen
fn job_text(j: (i64, bool)) -> String {
    format!("{} %{}", j.0, if j.1 { " ||" } else { "" })
}

// ------------------------------------------------------------------ Programm

impl App {
    fn hold_now_slots(&self) -> Hold {
        let b = self.busy_now();
        Hold {
            tool: self.tc.running(),
            probe: b.probe || self.places.reading(),
            macros: b.macros || b.frame,
            settings: b.settings || crate::rpjob::rp_sync_busy(),
            other: self.probe.busy()
                || self.runner.busy()
                || self.runner.card_writing()
                || self.link.checking
                || self.link.connecting()
                || self.pins.busy()
                || self.wf.busy()
                || self.fl.busy()
                || self.hold_active(),
        }
    }

    /// belegte Anschlüsse aller Maschinen
    pub(crate) fn all_taken(&self) -> Vec<String> {
        std::iter::once(&self.link).chain(self.slots.bg.iter().map(|m| &m.link)).filter_map(|l| l.taken().map(String::from)).collect()
    }
    /// … ist dieser Anschluss mit einer Maschine im Hintergrund verbunden?
    pub(crate) fn bg_taken(&self, target: &str) -> bool {
        self.slots.bg.iter().filter_map(|m| m.link.taken()).any(|t| same_target(t, target, &resolve))
    }
    /// … mit irgendeiner?
    pub(crate) fn port_taken(&self, target: &str) -> bool {
        self.link.taken().is_some_and(|t| same_target(t, target, &resolve)) || self.bg_taken(target)
    }

    /// jedes Bild (aus machine_tick, auch mit verdecktem Fenster): Meldungen der Maschinen im Hintergrund
    pub(crate) fn slots_tick(&mut self) {
        if self.slots.bg.is_empty() {
            return;
        }
        let ticks: Vec<Tick> = self.slots.bg.iter_mut().map(|m| m.tick(&self.tx)).collect();
        for t in ticks {
            for l in t.lines {
                self.log(l);
            }
            if let Some(n) = t.pierces {
                self.pierces_add(n);
            }
        }
        self.slots.bg.retain(Mach::keep);
    }

    /// Alles, was zu einer Maschine gehört, mit dem Platz tauschen. Schickt nichts
    fn slot_swap(&mut self, m: &mut Mach) {
        use std::mem::swap;
        swap(&mut self.slots.n, &mut m.n);
        swap(&mut self.link, &mut m.link);
        swap(&mut self.runner, &mut m.runner);
        swap(&mut self.sg, &mut m.sg);
        swap(&mut self.tc, &mut m.tc);
        swap(&mut self.pins, &mut m.pins);
        swap(&mut self.sp, &mut m.sp);
        swap(&mut self.wf, &mut m.wf);
        self.probe.swap_mach(&mut m.probe);
        self.b3.mac.swap_mach(&mut m.mac, &self.link);
        let on = self.link.connected();
        self.b3.sp.swap_mach(&mut m.sp_on, on);
        self.b3.keys.switch(on);
        self.b3.ov.switch(on);
        swap(&mut self.st.models.twoj.loaded, &mut m.two);
        self.mui.swap_form(&mut m.form);
        crate::connauto::switched(on);
        // Fenster mit Fragen, die der alten Maschine galten (nichts davon läuft, siehe Hold)
        self.places = Default::default();
        self.jt = Default::default();
    }

    /// Die andere Maschine `m` einsetzen; die bisherige kommt nach hinten (oder entfällt, wenn der Platz leer war)
    fn slot_take(&mut self, mut m: Mach) {
        // Bisherige: Art, gemerkte Maschine, Höhenkarte merken
        let map = crate::hmap::load(&crate::settings::Settings::load());
        let (mode, saved, next_map) = (std::mem::replace(&mut m.mode, self.cur_mode()), std::mem::replace(&mut m.saved, self.mset.saved.clone()), m.map.take());
        self.sg.park();
        self.runner.resume = None;
        self.slot_swap(&mut m);
        m.map = Some(map.clone());
        m.tool_said = false;
        if m.keep() {
            self.slots.bg.push(m);
            self.slots.bg.sort_by_key(|m| m.n);
        }
        // Neue: ihre Art und ihr Profil gelten wieder (das stellt auch die Baudrate um – danach gilt die des Platzes)
        let baud = self.mui.baud;
        self.mw_take(&mode, saved);
        self.mui.baud = baud;
        // Höhenkarte: die eigene; hat sie keine, ist die der anderen aus (sie gilt nur für das Material dort)
        let want = next_map.unwrap_or((map.0.clone(), false));
        if want != map {
            if let Err(e) = crate::hmap::store(want.0.as_ref(), want.1) {
                self.log(self.tx.tv("nat.lib.saveErr", &[("e", e)]));
            }
            if map.1 && !want.1 {
                self.log(self.tx.t("nat.slots.mapOff"));
            }
        }
        self.tc_selected();
        self.gpad_switch();
        self.sim_follow_job();
    }

    /// Darf jetzt gewechselt werden? Nein: die Konsole sagt, warum
    fn slot_may(&mut self) -> bool {
        match self.hold_now_slots().why() {
            Some(k) => {
                self.log(format!("[{}] {}", self.tx.t("ms.title"), plain(&self.tx.t(k))));
                false
            }
            None => true,
        }
    }

    /// Klick auf eine Maschine in der Liste (selectMachine)
    pub(crate) fn slot_select(&mut self, n: usize) {
        let Some(i) = self.slots.bg.iter().position(|m| m.n == n) else { return };
        // sie liest gerade ihr Koordinatensystem (dauert höchstens Sekunden): nicht mitten hinein wechseln
        if self.slots.bg[i].wcs.is_some() {
            self.log(format!("[{}] {}", self.tx.t("ms.title"), self.tx.t("nat.slots.busy")));
            return;
        }
        if !self.slot_may() {
            return;
        }
        let m = self.slots.bg.remove(i);
        self.slot_take(m);
        let name = self.tx.tv("ms.machineN", &[("n", n.to_string())]);
        self.log(self.tx.tv("nat.slots.selected", &[("name", name)]));
    }

    /// „Weitere Maschine“ (newMachineSlot): leerer Platz mit derselben Maschinen-Art; die anderen bleiben verbunden
    pub(crate) fn slot_new(&mut self) {
        if !self.link.connected() || !self.slot_may() {
            return;
        }
        self.slots.serial += 1;
        let mut m = Mach::new(self.slots.free_n(), self.slots.serial);
        (m.mode, m.saved) = (self.cur_mode(), self.mset.saved.clone());
        m.form.baud = self.mui.baud;
        self.slot_take(m);
        self.log(self.tx.t("ms.addHint"));
    }

    /// getrennten Platz mit geladenem Job entfernen
    fn slot_remove(&mut self, n: usize) {
        self.slots.bg.retain(|m| m.n != n || m.link.connected());
    }

    /// Stopp einer Maschine im Hintergrund: geht nur an sie, die ausgewählte merkt davon nichts
    pub(crate) fn slot_stop(&mut self, n: usize) {
        let Some(m) = self.slots.bg.iter().find(|m| m.n == n) else { return };
        let job = m.link.has_job();
        let r = m.link.stop();
        let head = self.tx.tv("ms.machineN", &[("n", n.to_string())]);
        let text = match r {
            Ok(()) => self.tx.t(if job { "m.stopping" } else { "m.stopNoJob" }),
            Err(e) if e == "not connected" => self.tx.t("ms.notConnected"),
            Err(e) => format!("{} {e}", self.tx.t("log.error")),
        };
        self.log(format!("[{head}] {text}"));
    }

    /// „Alle stoppen“
    pub(crate) fn slots_stop_all(&mut self, ctx: &egui::Context) {
        let mut n = 0;
        for m in &self.slots.bg {
            n += m.link.stop().is_ok() as usize;
        }
        if self.link.connected() {
            n += 1;
            self.stop_click(ctx);
        } else {
            self.vfd_halt();
        }
        self.log(self.tx.tv("ms.stopped", &[("n", n.to_string())]));
    }

    // -------------------------------------------------------------- Beenden

    /// Namen der Maschinen, die gerade arbeiten (dazu der Plotter beim Senden)
    fn working_names(&self) -> Vec<String> {
        let name = |n: usize| self.tx.tv("ms.machineN", &[("n", n.to_string())]);
        let mut l: Vec<(usize, String)> = self.slots.bg.iter().filter(|m| m.link.working()).map(|m| (m.n, name(m.n))).collect();
        let plot = self.plot.sending();
        if self.link.working() || (self.motion_here() && !plot) || self.tc.busy() {
            l.push((self.slots.n, name(self.slots.n)));
        }
        l.sort();
        l.into_iter().map(|x| x.1).chain(plot.then(|| self.tx.t("mode.plotter"))).collect()
    }

    /// Fenster soll zu: arbeitet noch etwas, bleibt es offen und fragt
    pub(crate) fn quit_check(&mut self, ctx: &egui::Context) {
        if self.slots.quit_ok || !ctx.input(|i| i.viewport().close_requested()) || self.working_names().is_empty() {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        // die Frage muss zu sehen sein, auch wenn das Fenster klein gemacht ist
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        // ein eben eingespieltes Update startet dann nicht von selbst neu (updater.rs)
        self.upd.close_cancelled();
        self.slots.quit_ask = Some(true);
        ctx.request_repaint();
    }

    /// jedes Bild: Rückfrage beim Beenden; Zeilen der arbeitenden Maschinen auf den Seiten ohne rechtes Feld
    pub(crate) fn slots_frame(&mut self, ctx: &egui::Context) {
        if let Some(new) = self.slots.quit_ask {
            let names = self.working_names();
            if names.is_empty() {
                self.slots.quit_ask = None; // inzwischen fertig: das Schließen ist wieder ein eigener Klick
            } else {
                self.slots.quit_ask = Some(false);
                let text = self.tx.tv("nat.quit.ask", &[("list", names.join(", "))]);
                let b = [(self.tx.t("nat.quit.stay"), true), (self.tx.t("nat.quit.go"), false)];
                match crate::startgate::question(ctx, "nat-quit-ask", &self.tx.t("nat.quit.title"), &text, &b, 0, new) {
                    Some(1) => {
                        (self.slots.quit_ask, self.slots.quit_ok) = (None, true);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Some(_) => self.slots.quit_ask = None,
                    None => {}
                }
            }
        }
        if self.slots.strip_pass == Some(ctx.cumulative_pass_nr()) || self.strip_rows().is_empty() {
            return;
        }
        let frame = egui::Frame::popup(&ctx.global_style());
        egui::Area::new(egui::Id::unique("nat-bg-machines")).anchor(Align2::LEFT_BOTTOM, vec2(12.0, -12.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            frame.show(ui, |ui| {
                let h = self.strip_rows().len() as f32 * STRIP_H;
                let (r, _) = ui.allocate_exact_size(vec2(330.0, h), Sense::hover());
                self.strip_paint(ui, r.min, r.width());
            });
        });
    }

    /// Alle Maschinen sicher trennen und darauf warten (Programm zu): der Halt geht an alle zur selben Zeit hinaus
    pub(crate) fn close_all_blocking(&mut self) {
        let all = std::iter::once(&mut self.link).chain(self.slots.bg.iter_mut().map(|m| &mut m.link)).filter_map(Link::close_begin).collect();
        Link::shut(all);
    }

    // -------------------------------------------------------------- Zeichnen

    fn rows(&self) -> Vec<Row> {
        let mut v: Vec<Row> = self.slots.bg.iter().map(|m| row_of(&m.link, m.n, &m.mode, false, m.tool_waits(), &self.tx)).collect();
        v.push(row_of(&self.link, self.slots.n, &self.cur_mode(), true, false, &self.tx));
        v.sort_by_key(|r| r.n);
        v
    }

    /// Maschinen im Hintergrund, die arbeiten oder an einem Werkzeugwechsel warten
    fn strip_rows(&self) -> Vec<Row> {
        if self.slots.bg.is_empty() {
            return vec![];
        }
        self.rows().into_iter().filter(|r| !r.selected && (r.working || r.tool)).collect()
    }

    /// Zeilen unter der Job-Leiste; gibt ihre Höhe zurück (0 = keine)
    pub(crate) fn bg_strip(&mut self, ui: &mut egui::Ui, at: Pos2, w: f32) -> f32 {
        self.slots.strip_pass = Some(ui.ctx().cumulative_pass_nr());
        self.strip_paint(ui, at, w)
    }

    fn strip_paint(&mut self, ui: &mut egui::Ui, at: Pos2, w: f32) -> f32 {
        let rows = self.strip_rows();
        let stop = self.tx.t("rp.stop");
        let bw = 34.0 + ui.painter().layout_no_wrap(stop.clone(), theme::font(10.0, W::Semi), TEXT).size().x;
        let mut hit = None;
        for (i, r) in rows.iter().enumerate() {
            let y = at.y + i as f32 * STRIP_H;
            let p = ui.painter();
            p.circle_filled(pos2(at.x + 5.0, y + 12.0), 4.0, r.dot);
            let what = match (r.tool, r.job) {
                (true, _) => format!("{} · {}", r.title, self.tx.t("nat.slots.toolWait")),
                (_, Some(j)) => format!("{} · {}", r.title, job_text(j)),
                _ => r.title.clone(),
            };
            let mut job = egui::text::LayoutJob::simple_singleline(what, theme::font(9.8, W::Semi), if r.tool { WARNING } else { TEXT });
            job.wrap = egui::text::TextWrapping::truncate_at_width(w - bw - 22.0);
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(at.x + 15.0, y + 12.0 - g.size().y / 2.0), g, TEXT);
            let b = Rect::from_min_size(pos2(at.x + w - bw, y + 1.0), vec2(bw, 22.0));
            let tip = self.tx.tv("nat.slots.stopTip", &[("name", r.title.clone())]);
            if crate::press::now(&theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::At(b), Some("stop"), &stop, true).on_hover_text(tip)) {
                hit = Some(r.n);
            }
        }
        if let Some(n) = hit {
            self.slot_stop(n);
        }
        rows.len() as f32 * STRIP_H
    }

    /// Liste „Maschinen“ oben unter „Verbinden“ (m_slots in src-wasm/connlist.rs). Ohne Verbindung und ohne andere
    /// Maschinen fehlt sie
    pub(crate) fn slots_ui(&mut self, ui: &mut egui::Ui) {
        if self.slots.bg.is_empty() && !self.link.connected() {
            return;
        }
        enum Do {
            Select(usize),
            Stop(usize),
            Remove(usize),
            New,
            All,
        }
        let mut act = None;
        let w = ui.available_width();
        let tx = &self.tx;
        ui.label(egui::RichText::new(tx.t("ms.title")).font(theme::font(10.8, W::Semi)));
        let rows = self.rows();
        for r in &rows {
            let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
            let hot = resp.hovered() || resp.has_focus();
            let resp = resp.on_hover_text(tx.t("ms.selectTip"));
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, r.selected, &r.title));
            let p = ui.painter();
            let fill = if r.selected { Color32::from_rgba_unmultiplied(109, 74, 255, 36) } else { Color32::from_white_alpha(8) };
            p.rect_filled(rect, 8, fill);
            p.rect_stroke(rect, 8, Stroke::new(1.0, if r.selected || hot { ACCENT } else { BORDER }), StrokeKind::Inside);
            p.circle_filled(pos2(rect.min.x + 13.0, rect.center().y), 5.0, r.dot);
            // rechts: Stopp bzw. Entfernen, davor der Stand des Jobs
            let mut right = rect.max.x - 8.0;
            if !r.selected && r.connected && (r.working || r.tool) {
                let b = Rect::from_min_size(pos2(right - 28.0, rect.center().y - 12.0), vec2(28.0, 24.0));
                let tip = tx.tv("nat.slots.stopTip", &[("name", r.title.clone())]);
                if crate::press::now(&theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::At(b), Some("stop"), "", true).on_hover_text(tip)) {
                    act = Some(Do::Stop(r.n));
                }
                right -= 34.0;
            } else if !r.selected && !r.connected {
                let b = Rect::from_min_size(pos2(right - 22.0, rect.center().y - 11.0), vec2(22.0, 22.0));
                if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::At(b), Some("xmark"), "", true).on_hover_text(tx.t("nat.slots.removeTip")).clicked() {
                    act = Some(Do::Remove(r.n));
                }
                right -= 28.0;
            }
            let p = ui.painter();
            if let Some(j) = r.job {
                let g = p.layout_no_wrap(job_text(j), theme::font(9.75, W::Bold), ACCENT);
                right -= g.size().x;
                p.galley(pos2(right, rect.center().y - g.size().y / 2.0), g, ACCENT);
                right -= 6.0;
            }
            let line = |text: String, f: egui::FontId, c: Color32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text, f, c);
                job.wrap = egui::text::TextWrapping::truncate_at_width((right - rect.min.x - 26.0).max(20.0));
                p.layout_job(job)
            };
            p.galley(pos2(rect.min.x + 26.0, rect.min.y + 5.0), line(r.title.clone(), theme::font(10.14, W::Bold), TEXT), TEXT);
            let (sub, c) = if r.tool { (tx.t("nat.slots.toolWait"), WARNING) } else { (r.sub.clone(), MUTED) };
            p.galley(pos2(rect.min.x + 26.0, rect.min.y + 20.0), line(sub, theme::font(8.6, W::Regular), c), c);
            if resp.clicked() && !r.selected && act.is_none() {
                act = Some(Do::Select(r.n));
            }
        }
        let add = self.link.connected();
        let all = rows.iter().filter(|r| r.connected).count() >= 2;
        let bw = (w - 4.0) / (add as u8 + all as u8).max(1) as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let bw = if add && all { bw } else { w };
            if add && theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::Flow(vec2(bw, 24.0)), None, &format!("+ {}", tx.t("ms.add")), true).clicked() {
                act = Some(Do::New);
            }
            if all && crate::press::now(&theme::text_button(ui, &mut self.icons, Btn::Danger, Slot::Flow(vec2(bw, 24.0)), Some("stop"), &tx.t("ms.stopAll"), true).on_hover_text(tx.t("ms.stopAllTip"))) {
                act = Some(Do::All);
            }
        });
        ui.add_space(6.0);
        match act {
            Some(Do::Select(n)) => self.slot_select(n),
            Some(Do::Stop(n)) => self.slot_stop(n),
            Some(Do::Remove(n)) => self.slot_remove(n),
            Some(Do::New) => self.slot_new(),
            Some(Do::All) => self.slots_stop_all(&ui.ctx().clone()),
            None => {}
        }
    }
}

/// Höhe einer Zeile unter der Job-Leiste
const STRIP_H: f32 = 25.0;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fakegrbl::Board;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    /// Das ganze Programm teilt sich Einstellungen und statische Felder: immer nur ein Test zugleich
    static ONE: Mutex<()> = Mutex::new(());

    pub(crate) struct T {
        pub(crate) app: App,
        pub(crate) ctx: egui::Context,
        _one: MutexGuard<'static, ()>,
    }

    pub(crate) fn app() -> T {
        app_with(|_| {})
    }
    fn app_with(set: impl FnOnce(&mut crate::natstore::Store)) -> T {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = crate::natstore::path() {
            let _ = std::fs::remove_file(p);
        }
        let mut st = crate::natstore::Store::load();
        set(&mut st);
        st.save().unwrap();
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None, None);
        app.tx = Texts::new("en");
        T { app, ctx, _one: one }
    }

    impl T {
        /// Bilder mit verdecktem Fenster (hidden.rs), bis `done` gilt
        pub(crate) fn until(&mut self, what: &str, done: impl Fn(&App) -> bool) {
            let t0 = Instant::now();
            loop {
                let (app, ctx) = (&mut self.app, self.ctx.clone());
                let _ = self.ctx.run_ui(Default::default(), |_| app.hidden_poll(&ctx));
                if done(&self.app) {
                    return;
                }
                assert!(t0.elapsed() < Duration::from_secs(20), "{what}: {} {:?}", self.app.link.state, self.app.st.log);
                std::thread::sleep(Duration::from_millis(4));
            }
        }
        pub(crate) fn run_for(&mut self, ms: u64) {
            let t0 = Instant::now();
            self.until("time", |_| t0.elapsed() > Duration::from_millis(ms));
        }
        /// Schein-Board an der ausgewählten Maschine
        pub(crate) fn connect(&mut self, name: &str) -> Board {
            let (b, rd, wr) = Board::start([-280.0, -180.0, -5.0], [-290.0, -190.0, -20.0], Box::new(|_| false));
            self.app.link.attach(rd, wr);
            self.app.link.target = name.into();
            self.until("connect", |a| a.link.state == "Idle" && a.link.firmware.is_some() && a.link.wpos.is_some());
            self.run_for(900); // Startfragen ($$, $I, $G …) sind durch …
            self.until("start questions", |a| a.hold_now_slots().why().is_none()); // … auch auf einem langsamen Rechner
            b
        }
        /// zwei verbundene Maschinen; ausgewählt ist Nummer 2
        fn two(&mut self) -> (Board, Board) {
            let a = self.connect("/dev/cu.a");
            self.app.slot_new();
            let b = self.connect("/dev/cu.b");
            assert_eq!((self.app.slots.n, self.app.slots.bg.len()), (2, 1));
            (a, b)
        }
        pub(crate) fn job(&mut self, text: &str) {
            let inp = crate::run::LoadIn { text, name: "x", mode: "mill", print: String::new(), s_max: 1000.0, spin: Default::default(), rotary: false, step: 0 };
            assert!(self.app.runner.load(&mut self.app.link, inp, &self.app.tx).1.is_some());
            let j = self.app.runner.job.as_ref().unwrap();
            self.app.runner.started = Some(j.id);
            let before = self.app.link.finished;
            self.app.link.start_job(j.send.to_vec()).unwrap();
            // ein sehr kurzer Auftrag kann schon fertig sein, bevor wir „Run“ gesehen haben
            self.until("job runs", |a| a.link.finished > before || (a.link.job.is_some() && a.link.state == "Run"));
        }
        fn bg(&self, n: usize) -> &Mach {
            self.app.slots.bg.iter().find(|m| m.n == n).expect("slot")
        }
        fn logged(&self, s: &str) -> usize {
            self.app.st.log.iter().filter(|l| l.contains(s)).count()
        }
    }

    pub(crate) const LONG: &str = "G21 G90\nG1 X200 F100\nG1 X10\nM5";

    #[test]
    fn why_a_switch_is_forbidden() {
        assert_eq!(Hold::default().why(), None, "a running job alone does not forbid it");
        assert_eq!(Hold { tool: true, probe: true, ..Hold::default() }.why(), Some("tc.noSwitch"));
        assert_eq!(Hold { probe: true, ..Hold::default() }.why(), Some("pr.running"));
        assert_eq!(Hold { macros: true, ..Hold::default() }.why(), Some("macro.block.busy"));
        assert_eq!(Hold { settings: true, ..Hold::default() }.why(), Some("nat.busy.settings"));
        assert_eq!(Hold { other: true, ..Hold::default() }.why(), Some("nat.slots.busy"));
        for l in ["de", "en", "fr", "es", "it", "nl", "pl", "zh"] {
            let t = Texts::new(l);
            for k in ["tc.noSwitch", "pr.running", "macro.block.busy", "nat.busy.settings", "nat.slots.busy", "ms.title", "ms.add", "ms.stopAll", "m.why.already-connected"] {
                assert!(t.has_key(k), "{l} {k}");
            }
        }
    }

    #[test]
    fn one_port_or_address_is_recognised_however_it_is_written() {
        let dns = |h: &str| -> Vec<IpAddr> {
            match h {
                "fluidnc.local" => vec!["192.168.1.5".parse().unwrap()],
                h => h.parse().into_iter().collect(),
            }
        };
        let same = |a: &str, b: &str| {
            assert_eq!(same_target(a, b, &dns), same_target(b, a, &dns), "{a} {b}");
            same_target(a, b, &dns)
        };
        for (a, b) in [
            ("/dev/cu.usb1", "/dev/cu.usb1"),
            ("/dev/cu.usb1", "/dev/tty.usb1"),
            ("COM3", "com3"),
            ("tcp://192.168.1.5:23", "tcp://192.168.1.5:23"),
            ("tcp://192.168.1.5", "tcp://192.168.1.5:23"),
            ("tcp://FluidNC.local:23", "tcp://192.168.1.5:23"),
            ("192.168.1.5", "tcp://192.168.1.5"),
            ("k40:0", "k40:0"),
        ] {
            assert!(same(a, b), "{a} {b}");
        }
        for (a, b) in [
            ("/dev/cu.usb1", "/dev/cu.usb2"),
            ("/dev/ttyUSB0", "/dev/ttyUSB1"),
            ("tcp://192.168.1.5:23", "tcp://192.168.1.6:23"),
            ("tcp://127.0.0.1:2301", "tcp://127.0.0.1:2302"),
            ("k40:0", "k40:1"),
            ("k40:0", "/dev/cu.usb1"),
            ("", ""),
        ] {
            assert!(!same(a, b), "{a} {b}");
        }
    }

    /// Was im Hintergrund zurückgehalten wird: alles, was von selbst fahren oder weitermachen würde
    #[test]
    fn only_a_plain_pause_is_not_held() {
        for l in ["de", "en", "pl"] {
            let note = crate::jobtext::ascii(&Texts::new(l).t("gc.toolChange")).replace("{i}", "2").replace("{name}", "3 mm").replace("{d}", "3");
            assert!(crate::tctab::needs_hold(&note, false), "{note}");
            assert!(crate::tctab::needs_hold(&crate::jobtext::ascii(&Texts::new(l).t("gc.remeasure")), false));
        }
        assert!(crate::tctab::needs_hold("", true));
        assert!(!crate::tctab::needs_hold("flip the part", false));
    }

    #[test]
    fn numbers_are_filled_up_and_ids_stay_unique() {
        let mut s = Slots { n: 3, ..Slots::default() };
        s.bg = vec![Mach::new(1, 1), Mach::new(4, 2)];
        assert_eq!(s.free_n(), 2);
        assert_eq!((link_id(1).as_str(), link_id(2).as_str()), ("m", "m2"));
    }

    /// Der wichtigste Test: was an die ausgewählte Maschine geht, kommt nie an der anderen an – in beide Richtungen,
    /// und das Auswählen selbst schickt nichts
    #[test]
    fn commands_reach_only_the_selected_machine() {
        let mut t = app();
        let (a, b) = t.two();
        let (la, lb) = (a.lines(), b.lines());
        t.run_for(400);
        assert_eq!((&a.lines(), &b.lines()), (&la, &lb), "idle: nothing is sent to either");
        t.app.link.send("G4 P0.02").unwrap();
        t.run_for(200);
        assert!(b.lines().contains(&"G4 P0.02".to_string()) && a.lines() == la);
        let lb = b.lines();
        t.app.slot_select(1);
        assert_eq!((t.app.slots.n, t.app.link.target.as_str()), (1, "/dev/cu.a"));
        t.run_for(1200);
        assert_eq!((&a.lines(), &b.lines()), (&la, &lb), "selecting sends nothing");
        t.app.link.send("G4 P0.03").unwrap();
        t.run_for(200);
        assert!(a.lines().contains(&"G4 P0.03".to_string()) && b.lines() == lb);
        // Zustand bleibt getrennt: die eine fährt, die andere steht
        t.app.link.send("$J=G21 G91 X-100 F100").unwrap();
        t.until("jog", |x| x.link.state == "Jog");
        assert_eq!(t.bg(2).link.state, "Idle");
        assert!(t.app.motion_now() && !t.app.slots.any_working());
        t.app.machine_stop();
        t.until("stopped", |x| x.link.state == "Idle");
        assert!(a.lines().contains(&"<0x85>".to_string()) && b.lines() == lb);
        t.app.close_all_blocking();
    }

    /// Job im Hintergrund: läuft weiter, hat eigenen Fortschritt und eigenen Stopp; der Stopp oben trifft nur die andere
    #[test]
    fn a_background_job_goes_on_and_has_its_own_stop() {
        let mut t = app();
        let (a, b) = t.two();
        a.sim.lock().unwrap().speed = 1.0;
        t.app.slot_select(1);
        t.job(LONG);
        let lb = b.lines();
        t.app.slot_select(2);
        assert_eq!(t.app.slots.n, 2);
        assert!(t.app.link.job.is_none() && t.app.runner.job.is_none() && t.bg(1).link.job.is_some());
        assert!(t.app.slots.any_job() && t.app.slots.any_working() && t.app.motion_now(), "file dialogs, staying awake, updates");
        assert_eq!(t.app.working_names(), vec!["Machine 1"]);
        assert_eq!(t.app.strip_rows().iter().map(|r| (r.n, r.working, r.job.is_some())).collect::<Vec<_>>(), vec![(1, true, true)]);
        // Stopp oben: nur Maschine 2 (sie steht – nichts geht zur anderen)
        t.app.machine_stop();
        t.run_for(500);
        assert!(t.bg(1).link.job.is_some() && t.bg(1).link.state == "Run");
        assert!(!a.lines().iter().any(|l| l == "<!>" || l == "<0x18>"), "{:?}", a.lines());
        // ihr eigener Stopp trifft nur sie
        let lb2 = b.lines();
        t.app.slot_stop(1);
        t.until("job ended", |x| x.slots.bg[0].link.job.is_none());
        t.until("stands", |x| !x.slots.any_working());
        assert!(a.lines().iter().any(|l| l == "<!>" || l == "<0x18>"), "{:?}", a.lines());
        assert_eq!(b.lines(), lb2);
        assert!(lb2.starts_with(&lb));
        assert!(t.app.link.last_done.is_none(), "the end of the job belongs to machine 1 alone");
        assert!(t.bg(1).link.last_done.is_some());
        assert!(t.logged("[Machine 1]") > 0);
        t.app.close_all_blocking();
    }

    /// Job im Hintergrund wird fertig: kein Makro „Job fertig“ beim Auswählen, kein Befehl irgendwohin
    #[test]
    fn a_job_finished_in_the_background_starts_no_macro() {
        let mut t = app_with(|s| {
            s.set(crate::macros::KEY, r#"[{"id":"mk1","name":"after","gcode":"M9"}]"#.into());
            s.set(crate::macros::KEY_EV, r#"{"done":"mk1"}"#.into());
        });
        let (a, _b) = t.two();
        t.app.slot_select(1);
        t.job("G21 G90\nG1 X30 F3000\nG1 X10\nM5");
        // Gegenprobe: bei der ausgewählten Maschine läuft das Makro
        t.until("done", |x| x.link.finished == 1);
        t.until("macro", |_| a.lines().iter().any(|l| l == "M9"));
        t.run_for(600);
        let n = |b: &Board| b.lines().iter().filter(|l| *l == "M9").count();
        assert_eq!(n(&a), 1);
        t.app.link.last_done = None;
        a.sim.lock().unwrap().speed = 3.0;
        t.job("G21 G90\nG1 X60 F1500\nG1 X10\nM5");
        t.app.slot_select(2);
        t.until("done behind", |x| x.slots.bg[0].link.finished == 2);
        t.run_for(800);
        assert!(t.bg(1).wcs.is_none() && !t.bg(1).link.watch.wcs().0.is_empty(), "it has read its own system already");
        let la = a.lines();
        t.app.slot_select(1);
        t.run_for(1500);
        assert_eq!((n(&a), a.lines()), (1, la));
        t.app.close_all_blocking();
    }

    /// The phone's Pause reaches every machine. One that stands at a tool change must not go into "Hold" (there the board
    /// answers no line of the change any more), one that moves without a job stops, one at rest is left alone
    #[test]
    fn a_pause_from_the_phone_at_a_tool_change_and_without_a_job() {
        use crate::remote::Act;
        let mut t = app();
        let (a, b) = t.two();
        t.app.slot_select(1);
        a.sim.lock().unwrap().speed = 2.0;
        t.job("G21 G90\nG1 X40 F1500\nM0 (flip the part)\nG1 X15\nM5");
        t.until("waits", |x| x.st.log.iter().any(|l| l.contains("Job paused: flip the part")) && x.link.state == "Idle");
        let (ca, cb) = (t.app.link.any_handle().unwrap(), t.app.slots.bg[0].link.any_handle().unwrap());
        t.run_for(300);
        crate::phonewin::act_on(Act::Pause, "m", &ca);
        crate::phonewin::act_on(Act::Pause, "m2", &cb);
        t.run_for(300);
        assert!(!a.lines().iter().chain(b.lines().iter()).any(|l| l == "<!>"), "{:?} {:?}", a.lines(), b.lines());
        assert_eq!((a.sim.lock().unwrap().state, b.sim.lock().unwrap().state), ("Idle", "Idle"));
        // it moves by hand at the change: now the pause stops it, and Resume gets it out of the hold again
        a.sim.lock().unwrap().state = "Hold";
        t.until("hold seen", |x| x.link.state.starts_with("Hold"));
        t.app.link.resume().unwrap();
        t.until("done", |x| x.link.finished == 1);
        // machine 2 drives without a job
        t.app.slot_select(2);
        t.app.link.send("$J=G21 G91 X50 F100").unwrap();
        t.until("jogs", |x| x.link.state == "Jog");
        crate::phonewin::act_on(Act::Pause, "m2", &cb);
        t.until("stands", |x| x.link.state != "Jog");
        assert!(b.pos()[0] < -240.0, "{:?}", b.pos());
        t.app.close_all_blocking();
    }

    /// A tool change that waited ends with the connection: nothing can be "begun" after connecting again
    #[test]
    fn a_waiting_tool_change_does_not_survive_the_connection() {
        let mut t = app();
        let _b = t.connect("/dev/cu.a");
        t.app.link.tool_change = Some(("x".into(), None, true));
        t.app.tc.held = true;
        t.app.link.tell("machine-disconnected", "{\"reason\":\"read\"}");
        t.until("lost", |x| !x.link.connected());
        assert!(t.app.link.tool_change.is_none() && !t.app.tc.busy());
        t.app.link.tool_change = Some(("x".into(), None, true));
        t.app.link.close();
        assert!(t.app.link.tool_change.is_none());
    }

    /// Werkzeugwechsel im Hintergrund: die Maschine bleibt stehen, auch nach dem Auswählen, bis jemand klickt
    #[test]
    fn a_tool_change_in_the_background_waits_for_a_click() {
        let mut t = app();
        let (a, b) = t.two();
        t.app.slot_select(1);
        a.sim.lock().unwrap().speed = 2.0;
        t.job("G21 G90\nG1 X40 F1500\nM6 T2\nG1 X15\nM5");
        t.app.slot_select(2);
        t.until("waits", |x| x.slots.bg[0].tool_waits() && x.slots.bg[0].link.state == "Idle");
        let (la, lb) = (a.lines(), b.lines());
        assert_eq!(t.logged("waiting for a tool change"), 1);
        assert!(t.app.strip_rows()[0].tool);
        t.run_for(500);
        assert!(!t.app.tc.busy(), "machine 2 knows nothing about it");
        t.app.slot_select(1);
        t.run_for(800);
        assert_eq!((&a.lines(), &b.lines()), (&la, &lb), "nothing moves from selecting");
        assert!(t.app.tc.busy() && !t.app.tc.running() && t.app.tc_blocks_pause());
        // … und zurück geht auch noch
        t.app.slot_select(2);
        assert_eq!(t.app.slots.n, 2);
        t.app.slot_select(1);
        t.app.machine_stop();
        t.until("ended", |x| x.link.job.is_none() && !x.tc.busy());
        assert_eq!(b.lines(), lb);
        t.app.close_all_blocking();
    }

    /// Antasten (hier: das Kennzeichen der Verbindung): kein Wechsel, und die Konsole sagt, warum
    #[test]
    fn a_half_finished_start_keeps_the_machine_selected() {
        let mut t = app();
        let (_a, _b) = t.two();
        t.app.link.checking = true;
        t.app.slot_select(1);
        assert_eq!(t.app.slots.n, 2);
        assert_eq!(t.logged("Something is still running"), 1);
        t.app.slot_new();
        assert_eq!(t.app.slots.n, 2);
        t.app.link.checking = false;
        t.app.slot_select(1);
        assert_eq!(t.app.slots.n, 1);
        t.app.close_all_blocking();
    }

    /// Beenden: fragt, solange etwas arbeitet; dann halten beide an – zur selben Zeit, nicht nacheinander
    #[test]
    fn quitting_asks_and_stops_every_machine() {
        let mut t = app();
        let (a, b) = t.two();
        for x in [&a, &b] {
            x.sim.lock().unwrap().speed = 1.0;
        }
        let close = |t: &mut T| {
            let mut i = egui::RawInput::default();
            i.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
            let (app, ctx) = (&mut t.app, t.ctx.clone());
            let out = t.ctx.run_ui(i, |_| app.quit_check(&ctx));
            out.viewport_output[&egui::ViewportId::ROOT].commands.contains(&egui::ViewportCommand::CancelClose)
        };
        assert!(!close(&mut t), "nothing works: closes as always");
        t.job(LONG);
        t.app.slot_select(1);
        assert!(close(&mut t), "the background machine alone is enough");
        assert_eq!(t.app.slots.quit_ask, Some(true));
        t.job(LONG);
        assert_eq!(t.app.working_names(), vec!["Machine 1", "Machine 2"]);
        t.app.slots.quit_ok = true;
        assert!(!close(&mut t), "confirmed");
        // Speichern-Frage danach abgebrochen: das Ja gilt nicht weiter
        t.app.slots.quit_cancelled();
        assert!(close(&mut t) && t.app.slots.asking_to_quit());
        let t0 = Instant::now();
        t.app.close_all_blocking();
        assert!(t0.elapsed() < Duration::from_millis(4200), "{:?}", t0.elapsed());
        for x in [&a, &b] {
            let l = x.lines();
            let at = |s: &str| l.iter().position(|y| y == s).unwrap_or_else(|| panic!("{s} {l:?}"));
            assert!(at("<!>") < at("<0x18>"));
        }
    }

    /// Fahrt ohne Job beim Beenden: auch sie wird angehalten. Steht die Maschine, kommt nichts
    #[test]
    fn quitting_stops_a_jog_and_leaves_an_idle_machine_alone() {
        let mut t = app();
        let (a, b) = t.two();
        b.sim.lock().unwrap().speed = 1.0;
        t.app.link.send("$J=G21 G91 X100 F100").unwrap();
        t.until("jog", |x| x.link.state == "Jog");
        let la = a.lines();
        t.app.close_all_blocking();
        assert!(b.lines().contains(&"<0x85>".to_string()), "{:?}", b.lines());
        assert_eq!(a.lines(), la);
    }

    /// Derselbe Anschluss zweimal: abgelehnt, die Maschine im Hintergrund merkt nichts
    #[test]
    fn the_same_port_twice_is_refused() {
        let mut t = app();
        let a = t.connect("/dev/cu.a");
        t.app.slot_new();
        assert!(t.app.bg_taken("/dev/tty.a") && t.app.port_taken("/dev/cu.a") && !t.app.port_taken("/dev/cu.b"));
        let la = a.lines();
        t.app.mui.port = "/dev/cu.a".into();
        let ctx = t.ctx.clone();
        t.app.connect(ctx);
        assert!(!t.app.link.connecting() && !t.app.link.connected());
        assert_eq!(t.logged(&t.app.tx.t("m.why.already-connected")), 1);
        t.run_for(200);
        assert_eq!(a.lines(), la);
        // leerer Platz entfällt beim Zurückwechseln, die erste ist wieder allein wie am Anfang
        t.app.slot_select(1);
        assert!(t.app.slots.bg.is_empty() && t.app.link.connected() && t.app.slots.n == 1);
        t.app.close_all_blocking();
    }

    /// Abriss im Hintergrund: ohne Job verschwindet der Platz, mit geladenem Job bleibt er zum Fortsetzen
    #[test]
    fn a_lost_background_machine_keeps_its_job() {
        let mut t = app();
        let (a, b) = t.two();
        drop(b);
        t.app.slot_select(1);
        t.app.slots.bg[0].link.close_blocking();
        t.run_for(50);
        assert!(t.app.slots.bg.is_empty(), "nothing to keep");
        a.sim.lock().unwrap().speed = 1.0;
        t.job(LONG);
        t.app.slot_new();
        t.app.slots.bg[0].link.close_blocking();
        t.run_for(50);
        assert!(!t.bg(1).link.connected() && t.bg(1).runner.job.is_some());
        t.app.slot_remove(1);
        assert!(t.app.slots.bg.is_empty());
    }

    /// Zeichnen: allein ohne Verbindung keine Liste, keine Zeile unter der Job-Leiste; mit zweien beides
    #[test]
    fn a_single_machine_looks_as_before() {
        let mut t = app();
        let draw = |t: &mut T| {
            let (app, mut h, mut list) = (&mut t.app, 0.0, 0.0);
            let _ = t.ctx.run_ui(Default::default(), |ui| {
                h = app.bg_strip(ui, pos2(0.0, 0.0), 300.0);
                let y = ui.cursor().min.y;
                app.slots_ui(ui);
                list = ui.cursor().min.y - y;
            });
            (h, list)
        };
        assert_eq!(draw(&mut t), (0.0, 0.0));
        let a = t.connect("/dev/cu.a");
        assert_eq!(draw(&mut t).0, 0.0, "one machine: no row under the job bar");
        a.sim.lock().unwrap().speed = 1.0;
        t.job(LONG);
        assert_eq!(draw(&mut t).0, 0.0);
        t.app.slot_new();
        let (h, list) = draw(&mut t);
        assert_eq!(h, STRIP_H);
        assert!(list > 80.0);
        t.app.close_all_blocking();
    }

    /// Issue #26: „Zur Maschine“ zeigt den Job in der Simulation; ohne Job bleibt die Seite. Beides schickt nichts
    #[test]
    fn to_machine_opens_the_simulation() {
        use crate::shell::Page;
        let mut t = app();
        t.app.project.shapes_mut().clear();
        t.app.st.page = Page::Design;
        t.app.to_machine();
        assert!(t.app.runner.job.is_none() && t.app.st.page == Page::Design, "{:?}", t.app.st.log);
        t.app.project.shapes_mut().push(serde_json::json!({ "id": "a", "type": "polyline", "closed": true, "x": 100.0, "y": 100.0, "w": 80.0, "h": 60.0, "rotation": 0, "millingMode": "outside", "millingDepth": -2,
            "points": [{ "x": 100.0, "y": 100.0 }, { "x": 180.0, "y": 100.0 }, { "x": 180.0, "y": 160.0 }, { "x": 100.0, "y": 160.0 }] }));
        t.app.to_machine();
        assert!(t.app.runner.job.is_some() && t.app.st.page == Page::Sim, "{:?}", t.app.st.log);
        assert!(t.app.link.job.is_none());
    }

    /// Lange Drücke (press.rs) mit dem ganzen Programm: Maus 1,5 s auf dem Knopf `label`, Zeilen ans Board danach.
    /// `leave`: nach 1,2 s herunter, kurz darauf zurück, immer noch gedrückt
    fn long_press(t: &mut T, b: &Board, label: &str, leave: bool, draw: fn(&mut App, &mut egui::Ui)) -> (Vec<String>, f64) {
        press_until(t, b, label, leave, draw, &["<0x85>", "M5"])
    }

    /// … und wann eine der Zeilen `off` zum ersten Mal ankam
    pub(crate) fn press_until(t: &mut T, b: &Board, label: &str, leave: bool, draw: fn(&mut App, &mut egui::Ui), offs: &[&str]) -> (Vec<String>, f64) {
        let (l, off, _) = press_timed(t, b, label, leave, draw, offs);
        (l, off)
    }

    /// … and how many real seconds after the press that was: a time limit of the program follows the real clock
    fn press_timed(t: &mut T, b: &Board, label: &str, leave: bool, draw: fn(&mut App, &mut egui::Ui), offs: &[&str]) -> (Vec<String>, f64, f64) {
        use egui::{pos2, vec2, Event, Modifiers, PointerButton, Rect};
        let (before, t0) = (b.lines().len(), Instant::now());
        let (mut at, mut step, mut off) = (None, 0, None);
        // The clock of the test counts at most 60 ms per picture: a computer that hangs for a moment (GitHub, Windows) is not
        // a program that stops too late. Waiting on purpose would still show, because the pictures go on meanwhile
        let (mut s, mut real, mut longest) = (0.0, 0.0, 0.0_f64);
        let (mut pressed, mut held) = (0.0, f64::NAN);
        loop {
            let dt = t0.elapsed().as_secs_f64() - real;
            real += dt;
            s += dt.min(0.06);
            longest = longest.max(dt);
            let mut events = vec![];
            if let Some(p) = at {
                let btn = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
                let due = [0.1, 0.2, 1.4, 1.5, 1.7, 2.3];
                if step < due.len() && s >= due[step] {
                    match step {
                        0 => events.push(Event::PointerMoved(p)),
                        1 => {
                            pressed = real;
                            events.push(btn(true));
                        }
                        2 if leave => events.push(Event::PointerMoved(pos2(790.0, 890.0))),
                        3 if leave => events.push(Event::PointerMoved(p)),
                        4 => events.push(btn(false)),
                        _ => {}
                    }
                    step += 1;
                }
                if step == due.len() {
                    break;
                }
            }
            let inp = egui::RawInput { time: Some(s), screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 900.0))), events, ..Default::default() };
            let app = &mut t.app;
            let out = t.ctx.run_ui(inp, |ui| {
                let ctx = ui.ctx().clone();
                app.machine_poll(&ctx);
                app.spindle_poll(&ctx);
                app.light_poll(&ctx);
                app.holdjog_poll(&ctx);
                ui.set_width(340.0);
                draw(app, ui);
            });
            if at.is_none() {
// Mitte der Beschriftung
                at = out.shapes.iter().find_map(|c| match &c.shape {
                    egui::Shape::Text(x) if x.galley.text() == label => Some(x.visual_bounding_rect().center()),
                    _ => None,
                });
            }
            if off.is_none() && b.lines()[before..].iter().any(|l| offs.contains(&l.as_str())) {
                off = Some(s);
                held = t0.elapsed().as_secs_f64() - pressed;
                println!("off at {s:.3} s (real {real:.3} s, longest picture {longest:.3} s)");
            }
            assert!(s < 20.0, "{label} {at:?} {:?}", t.app.st.log);
            std::thread::sleep(Duration::from_millis(4));
        }
        (b.lines()[before..].to_vec(), off.unwrap_or(f64::NAN), held)
    }

    pub(crate) fn laser(t: &mut T) {
        let p = &mut t.app.project;
        p.data.insert("machineMode".into(), "laser".into());
        if let Some(b) = p.data.get_mut("beds").and_then(|b| b.get_mut(0)) {
            b["mode"] = "laser".into();
        }
        assert_eq!(p.bed_mode(p.active), "laser");
    }

    /// Issue 25: ein Pfeil wirkt auch nach langem Drücken, genau einmal
    #[test]
    fn long_press_on_an_arrow_moves_one_step() {
        let mut t = app();
        let b = t.connect("/dev/cu.a");
        t.app.mui.hold = false;
        let jogs = |l: &[String]| l.iter().filter(|l| l.starts_with("$J=")).count();
        let (l, _) = long_press(&mut t, &b, "X+", false, |a, ui| a.jog_body(ui));
        assert_eq!(jogs(&l), 1, "{l:?}");
        // vorher heruntergezogen: kein Schritt
        let (l, _) = long_press(&mut t, &b, "X+", true, |a, ui| a.jog_body(ui));
        assert_eq!(jogs(&l), 0, "{l:?}");
    }

    /// „Fahren, solange gedrückt“: fährt bis zum Loslassen, nicht nur 0,8 s; nach dem Verlassen nie von selbst weiter
    #[test]
    fn hold_to_drive_lasts_until_release() {
        let mut t = app();
        let b = t.connect("/dev/cu.a");
        t.app.mui.hold = true;
        for leave in [false, true] {
            let (l, off) = long_press(&mut t, &b, "X+", leave, |a, ui| a.jog_body(ui));
            let n = l.iter().filter(|l| l.starts_with("$J=")).count();
            assert!(n >= 10, "{n} {l:?}");
            let end = if leave { 1.4 } else { 1.7 };
            assert!(off >= end - 0.01 && off < end + 0.45, "{off}");
            let stop = l.iter().position(|l| l == "<0x85>").unwrap();
            assert!(!l[stop..].iter().any(|l| l.starts_with("$J=")), "{l:?}");
        }
    }

    use crate::shell::Page;

    /// Rechte Spalte der Simulation, so hoch wie ein Fenster mit 850 Punkten
    fn side(a: &mut App, ui: &mut egui::Ui) {
        a.st.page = Page::Sim;
        a.sim_side(ui, egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(340.0, 850.0)));
    }

    /// Issue 38: die Pfeile auf der Simulations-Seite fahren wie im Maschinen-Reiter – ein Schritt je Druck, gehalten bis
    /// zum Loslassen oder Verlassen, und sofort Schluss, wenn die Seite wechselt
    #[test]
    fn jogging_from_the_simulation_page() {
        let mut t = app();
        let b = t.connect("/dev/cu.a");
        let jogs = |l: &[String]| l.iter().filter(|l| l.starts_with("$J=")).count();
        t.app.mui.hold = false;
        let (l, _) = long_press(&mut t, &b, "X+", false, side);
        assert_eq!(jogs(&l), 1, "{l:?}");
        t.app.mui.hold = true;
        // Seite nach 1 s verlassen, die Maus bleibt gedrückt
        let away: fn(&mut App, &mut egui::Ui) = |a, ui| {
            if ui.input(|i| i.time) < 1.0 {
                side(a, ui);
            }
        };
        for (leave, draw, end) in [(false, side as fn(&mut App, &mut egui::Ui), 1.7), (true, side, 1.4), (false, away, 1.0)] {
            let (l, off) = long_press(&mut t, &b, "X+", leave, draw);
            assert!(jogs(&l) >= 5, "{l:?}");
            assert!(off >= end - 0.01 && off < end + 0.45, "{off} {end}");
            let stop = l.iter().position(|l| l == "<0x85>").unwrap();
            assert_eq!(jogs(&l[stop..]), 0, "{l:?}");
        }
    }

    /// Ein Bild mit der rechten Spalte der Simulation (Höhe `h`) oder den Pfeilen des Maschinen-Reiters und diesen Tasten
    fn frame(t: &mut T, h: Option<f32>, key: Option<(egui::Key, bool)>) -> egui::FullOutput {
        let area = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(340.0, h.unwrap_or(850.0)));
        let events = key.map(|(key, pressed)| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE }).into_iter().collect();
        let app = &mut t.app;
        app.st.page = if h.is_some() { Page::Sim } else { Page::Design };
        t.ctx.run_ui(egui::RawInput { screen_rect: Some(area), events, ..Default::default() }, |ui| {
            let ctx = ui.ctx().clone();
            app.machine_poll(&ctx);
            app.keyjog_poll(&ctx);
            app.holdjog_poll(&ctx);
            if h.is_some() { app.sim_side(ui, area) } else { app.jog_body(ui) }
        })
    }

    /// Die Pfeiltasten gehören auf der Simulations-Seite dem Abspieler: sie fahren dort nie, auch wenn „Mit der Tastatur
    /// fahren“ im Maschinen-Reiter eingeschaltet war
    #[test]
    fn arrow_keys_never_move_the_machine_from_the_simulation_page() {
        let mut t = app();
        let b = t.connect("/dev/cu.a");
        t.app.mui.hold = false;
        let moved = |t: &mut T, h: Option<f32>| {
            (t.app.b3.keys.on, t.app.b3.hold.key) = (true, None);
            let before = b.lines().len();
            for k in [None, None, Some((egui::Key::ArrowRight, true)), None, Some((egui::Key::ArrowRight, false))] {
                frame(t, h, k);
                std::thread::sleep(Duration::from_millis(60));
            }
            b.lines()[before..].iter().any(|l| l.starts_with("$J="))
        };
        assert!(!moved(&mut t, Some(850.0)));
        assert!(moved(&mut t, None), "{:?}", t.app.st.log);
    }

    /// Stopp steht auf der Simulations-Seite immer ganz oben im Bild, verbunden oder nicht, auch im kleinsten Fenster
    #[test]
    fn stop_never_scrolls_away_on_the_simulation_page() {
        let mut t = app();
        let label = t.app.tx.t("rp.stop");
        let at = |t: &mut T, h: f32| {
            frame(t, Some(h), None);
            let out = frame(t, Some(h), None);
            let r = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(x) if x.galley.text() == label => Some((x.visual_bounding_rect(), c.clip_rect)),
                _ => None,
            });
            let (r, clip) = r.expect("no stop button");
            assert!(clip.contains_rect(r) && r.max.y < 110.0, "{r:?} {clip:?}");
            r.center()
        };
        let free = at(&mut t, 850.0);
        assert_eq!(at(&mut t, 554.0), free);
        let _b = t.connect("/dev/cu.a");
        assert_eq!((at(&mut t, 850.0), at(&mut t, 554.0)), (free, free));
    }

    /// Testschuss: bleibt an, solange gedrückt wird, endet beim Loslassen oder Verlassen und an der Zeitgrenze
    #[test]
    fn test_fire_lasts_until_release_or_the_limit() {
        let mut t = app_with(|s| s.set("cnc_craft_laser_test_max", "10".into()));
        laser(&mut t);
        let b = t.connect("/dev/cu.a");
        let label = t.app.tx.t("lf.fire");
        let on = |l: &[String]| l.iter().filter(|l| l.contains("M3")).count();
        for leave in [false, true] {
            let (l, off) = long_press(&mut t, &b, &label, leave, |a, ui| a.spindle_section(ui));
            let end = if leave { 1.4 } else { 1.7 };
            assert_eq!(on(&l), 1, "{l:?}");
            assert!(off >= end - 0.01 && off < end + 0.45, "{off} {l:?}");
        }
        // Zeitgrenze 1 s: aus, obwohl weiter gedrückt wird, und kein zweiter Schuss
        drop(t);
        let mut t = app_with(|s| s.set("cnc_craft_laser_test_max", "1".into()));
        laser(&mut t);
        let b = t.connect("/dev/cu.a");
        let (l, off, held) = press_timed(&mut t, &b, &label, false, |a, ui| a.spindle_section(ui), &["M5"]);
        assert_eq!(on(&l), 1, "{l:?}");
        // the limit follows the real clock, so on a slow computer less time passes on the clock of the test
        assert!(held >= 1.0 && off < 1.65, "{held} {off} {l:?}");
    }
}
