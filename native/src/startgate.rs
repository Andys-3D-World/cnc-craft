//! VOR DEM START – die Fragen der App, die vor run.rs kommen, und alles, was danach noch zu sagen ist. Ein einziger Weg
//! für Start, Fortsetzen, SD-Karte und Prüf-Lauf (`go_from`):
//!   läuft schon etwas? → passt der Job noch zur Zeichnung und den Einstellungen? → Maschine da (sonst Vorführung)? →
//!   Werkzeugmagazin → run.rs (liest `$$`, prüft die Grenzen, Checkliste, sendet).
//! „Neu bauen“ und „Werkzeug holen“ starten nie den Job: danach ist Start wieder ein eigener Klick. Die Fragen sind
//! gewöhnliche Fenster: Stopp bleibt erreichbar, und ein Stopp beendet die Frage.
use crate::demojob::{Demo, Ev};
use crate::jobstale::{self, Built, Now};
use crate::run;
use crate::sdcard::To;
use crate::settings::Settings;
use crate::tcmag::RackAsk;
use crate::texts::plain;
use crate::App;
use eframe::egui;
use std::time::{Duration, Instant};

/// Was losgehen soll
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Go {
    Start,
    /// ab dieser Zeile (0-basiert)
    Resume(usize),
    Card(To),
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    /// Job passt nicht mehr: alt starten / abbrechen / neu bauen (nur bei Jobs aus der Zeichnung)
    Stale { go: Go, rebuild: bool },
    /// Magazin geht gerade nicht: abbrechen oder von Hand wechseln
    Hand { go: Go, text: String, sure: bool },
    /// erstes Werkzeug holen (Platz)
    First { n: f64, text: String },
    /// die Prüfung hat eine Gefahr gefunden oder läuft noch, und die Start-Checkliste (die das sonst zeigt) ist aus
    Check { go: Go, hand: bool },
    /// trennen, obwohl etwas läuft
    Disconnect,
    /// falsches oder altes Bett eines geteilten Teils
    Split { ask: crate::splitask::SplitAsk, bed: usize },
}

#[derive(Debug, Clone, PartialEq)]
struct Ask {
    what: What,
    /// Stopp-Zähler beim Öffnen: nach einem Stopp gilt die Frage nicht mehr
    epoch: u64,
    job: Option<u64>,
    new: bool,
}

/// Zustand rund um den Start
#[derive(Default)]
pub struct StartUi {
    /// der aus der Zeichnung gebaute Job
    pub built: Option<Built>,
    /// Job und seine Hinweise, dass die Spannmutter ans Material kommen kann (stickout.rs)
    pub nut: Option<(u64, Vec<String>)>,
    /// Prüfung des Auftrags (checkwin.rs) und ob ihr Fenster offen ist
    pub check: Option<crate::checkwin::Check>,
    pub check_open: bool,
    /// Prüfung der Zeichnung auf Knopfdruck; das Fenster zeigt sie statt der des Jobs. Den Start kümmert sie nicht
    pub check_free: Option<crate::checkwin::Check>,
    ask: Option<Ask>,
    pub demo: Option<Demo>,
    /// Ergebnis des Prüf-Laufs (chkrun.rs)
    pub report: Option<crate::chkrun::Report>,
    /// die Frage zum geteilten Teil ist beantwortet, die zum Wenden noch offen (splitask.rs, twowin.rs)
    split_ok: bool,
    /// „Werkzeug holen“ läuft für diesen Platz
    getting: Option<f64>,
    /// verbunden seit; None = getrennt oder schon gemeldet
    conn_at: Option<Instant>,
    was_conn: bool,
    finished: u64,
}

impl StartUi {
    /// Maschine geht in den Hintergrund (slots.rs): offene Fragen und Berichte sind zu
    pub fn park(&mut self) {
        (self.ask, self.report, self.check_open) = (None, None, false);
    }
}

/// Zeit, nach der eine stumme Steuerung gemeldet wird (connw.rs der App)
const SILENT: Duration = Duration::from_millis(4500);

/// Frage-Fenster: Knöpfe (Text, Vorgabe?) – Antwort: welcher; Escape und Schließen = `cancel`
pub(crate) fn question(ctx: &egui::Context, id: &str, title: &str, text: &str, buttons: &[(String, bool)], cancel: usize, new: bool) -> Option<usize> {
    let (mut open, mut hit) = (true, None);
    crate::theme::window(title)
        .id(egui::Id::unique(id))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(text);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (i, (t, main)) in buttons.iter().enumerate() {
                    let r = crate::pagelook::button(ui, t, *main, false, true);
                    if *main && new {
                        r.request_focus();
                    }
                    if r.clicked() {
                        hit = Some(i);
                    }
                }
            });
        });
    if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(cancel);
    }
    hit
}

impl App {
    fn say_all(&mut self, lines: Vec<String>) {
        for l in lines {
            self.log(l);
        }
    }

    /// eine Frage vor dem Start ist noch offen
    pub(crate) fn sg_asking(&self) -> bool {
        self.sg.ask.is_some()
    }
    fn job_id(&self) -> Option<u64> {
        self.runner.job.as_ref().map(|j| j.id)
    }

    fn ask_now(&mut self, what: What) {
        self.sg.ask = Some(Ask { what, epoch: self.link.stops(), job: self.job_id(), new: true });
    }

    /// Fingerabdruck von jetzt für den geladenen Job (jobstale.rs)
    pub(crate) fn print_now(&self) -> String {
        let grbl = self.link.connected().then_some(&self.link.settings);
        Now { project: &self.project, tx: &self.tx, grbl }.print(self.sg.built.as_ref(), self.job_id())
    }

    /// Nach „Zur Maschine“: merken, woraus der Job gebaut wurde
    pub(crate) fn built_now(&mut self, print: String, text: std::sync::Arc<String>, first: Option<u32>) {
        let Some(id) = self.job_id() else { return };
        let st = Settings::load();
        let first_tool = first.and_then(|n| {
            let tools = crate::gcode::Job { project: &self.project, settings: &st, tx: &self.tx, grbl: None }.tools_now();
            tools.get((n as usize).checked_sub(1)?)?["id"].as_str().map(String::from)
        });
        let back = self.two_active().map(|_| self.project.back_shown(self.project.active));
        self.sg.built = Some(Built { id, print, text, accepted: None, back, step2: self.project.laser_step(), first_tool });
    }

    /// „Alte Version starten“: der Job gilt für den Stand von jetzt als passend, bis sich wieder etwas ändert
    fn accept_old(&mut self) {
        let now = match self.sg.built.as_ref().filter(|b| Some(b.id) == self.job_id()) {
            None => run::fingerprint(&self.project),
            Some(b) => {
                let st = Settings::load();
                let grbl = self.link.connected().then_some(&self.link.settings);
                let g = Now { project: &self.project, tx: &self.tx, grbl }.gcode(b, &st);
                let p = jobstale::print_of(&self.project, &st);
                if let Some(b) = self.sg.built.as_mut() {
                    (b.accepted, b.print) = (g, p.clone());
                }
                p
            }
        };
        if let Some(j) = self.runner.job.as_mut() {
            j.print = now;
        }
    }

    /// Warum jetzt nichts starten darf (anderer Ablauf fährt), als Text
    pub(crate) fn busy_text(&self) -> Option<String> {
        self.busy_now().why().map(|k| self.tx.t(k))
    }

    /// Start, Fortsetzen, SD-Karte, Prüfen: `hand` = die Werkzeuge dieses Laufs wechselt der Nutzer von Hand
    pub(crate) fn go_from(&mut self, go: Go, hand: bool) {
        if self.sg.demo.is_some() || self.link.has_job() || self.link.job.is_some() {
            self.log(self.tx.t("stream.alreadyRunning"));
            return;
        }
        if self.runner.busy() || self.sg.ask.is_some() {
            return;
        }
        if let Some(t) = self.busy_text() {
            self.log(t);
            return;
        }
        let Some(job) = self.runner.job.as_ref().filter(|j| !j.lines.is_empty()) else {
            self.log(self.tx.t("stream.noGcode"));
            return;
        };
        let (mode, send, total, step, list) = (job.mode.clone(), job.send.clone(), job.lines.clone(), job.step, job.list_kind().to_string());
        // Fräsen + Laser: gestartet wird nur der Schritt, den man gerade sieht
        if step > 0 && (step == 2) != self.project.laser_step() {
            let name = |s: u8| self.tx.t(&format!("lst.step{s}"));
            self.log(self.tx.tv("lst.otherStep", &[("loaded", name(step)), ("shown", name(3 - step))]));
            return;
        }
        if go == Go::Card(To::Dry) && mode == "lathe" {
            self.log(self.tx.t("dry.noLathe"));
            return;
        }
        if matches!(go, Go::Card(To::Check | To::Dry)) && !(self.link.connected() && run::grbl_family(self.link.firmware.as_deref(), self.link.last_status.is_some()) && self.link.is_grbl()) {
            self.log(self.tx.t(if go == Go::Card(To::Dry) { "dry.needGrbl" } else { "chk.needGrbl" }));
            return;
        }
        let print = self.print_now();
        if self.runner.job.as_ref().is_some_and(|j| j.stale(&print)) {
            let rebuild = self.sg.built.as_ref().is_some_and(|b| Some(b.id) == self.job_id());
            self.ask_now(What::Stale { go, rebuild });
            return;
        }
        if !self.link.connected() {
            match go {
                Go::Card(_) => self.log(self.tx.t("conn.connectFirst")),
                _ if self.link.connecting() => self.log(self.tx.t("conn.connectFirst")),
                Go::Start => self.demo_start(total.to_vec(), 0),
                Go::Resume(n) => self.demo_start(total.to_vec(), n),
            }
            return;
        }
        // Prüfung des Auftrags: ohne Start-Checkliste muss eine Gefahr hier bestätigt werden
        let checklist = Settings::load().get(run::CHECKLIST_KEY);
        if go == Go::Start {
            self.check_need();
            let ack = self.sg.check.as_ref().is_some_and(|c| c.ack);
            if run::checklist(&list, checklist.as_deref()).is_none() && self.check_gate().stops() && !ack {
                self.ask_now(What::Check { go, hand });
                return;
            }
        }
        // Werkzeugmagazin (magazine_allows): nur Fräse an einer GRBL-Steuerung; die Karte kennt keinen Werkzeugwechsel
        self.runner.rack_on = None;
        if matches!(go, Go::Start | Go::Resume(_)) && mode == "mill" && self.link.is_grbl() && !hand {
            if let Some(gate) = self.rack_on_now() {
                let first = if go == Go::Start { self.sg.built.as_ref().filter(|b| Some(b.id) == self.job_id()).and_then(|b| b.first_tool.clone()) } else { None };
                match crate::tcmag::start_question(&gate, &send, first.as_deref(), &self.tx) {
                    RackAsk::Fine => {}
                    RackAsk::Sure(t) => {
                        self.log(t);
                        return;
                    }
                    RackAsk::Hand(t) => {
                        self.ask_now(What::Hand { go, text: plain(&t), sure: gate.sure });
                        return;
                    }
                    RackAsk::First(n) => {
                        let tool = first.and_then(|id| gate.ids.iter().find(|t| t.0 == id).map(|t| t.1.clone())).unwrap_or_default();
                        let now = self.mag_spindle_text(&gate.m);
                        let text = plain(&self.tx.tv("mag.firstAsk", &[("tool", tool), ("n", crate::jsmath::js_num(n)), ("now", now)]));
                        self.ask_now(What::First { n, text });
                        return;
                    }
                }
                self.runner.rack_on = Some(gate);
            }
        }
        self.runner.conn_opts = self.conn_opts_now();
        let now = Instant::now();
        let out = match go {
            Go::Start => self.runner.click(&mut self.link, &print, checklist, now, &self.tx),
            Go::Resume(n) => self.runner.resume_click(&mut self.link, &print, n, now, &self.tx),
            Go::Card(to) => self.runner.card_click(&mut self.link, &print, checklist, to, now, &self.tx),
        };
        self.say_all(out);
    }

    /// Jedes Bild: offene Frage, Vorführung, Prüf-Lauf, Hinweise nach dem Job
    pub(crate) fn sg_frame(&mut self, ctx: &egui::Context) {
        crate::filedlg::set_locked(self.motion_now());
        if crate::filedlg::take_refused() {
            self.log(self.tx.t("nat.dlg.motion"));
        }
        self.check_poll();
        self.ask_frame(ctx);
        self.check_window(ctx);
        if self.sg.split_ok && !self.two_asking() {
            self.sg.split_ok = false;
        }
        self.demo_frame(ctx);
        self.chk_window(ctx);
        if let Some(n) = self.sg.getting {
            if !self.tc.busy() {
                self.sg.getting = None;
                if self.mag_now().get().in_spindle == n {
                    self.log(self.tx.t("mag.firstDone"));
                }
            }
        }
    }

    /// Auch mit verdecktem Fenster (hidden.rs): was die Verbindung betrifft
    pub(crate) fn sg_tick(&mut self, ctx: &egui::Context) {
        self.chk_poll();
        // stumme Steuerung nach dem Verbinden melden
        let conn = self.link.connected();
        if conn != self.sg.was_conn {
            self.sg.was_conn = conn;
            self.sg.conn_at = conn.then(Instant::now);
        }
        if let Some(t) = self.sg.conn_at {
            if !self.link.is_grbl() || self.link.firmware.is_some() {
                self.sg.conn_at = None;
            } else if t.elapsed() >= SILENT {
                self.sg.conn_at = None;
                self.log(self.tx.t("m.noGrblAnswer"));
            } else {
                ctx.request_repaint_after(SILENT.saturating_sub(t.elapsed()) + Duration::from_millis(20));
            }
        }
        // eine Maschine ist da: die Vorführung endet (sie hat nie etwas gesendet)
        if conn && self.sg.demo.take().is_some() {
            self.log(self.tx.t("stream.aborted"));
        }
        // ein Schritt ist fertig – sagen, was als Nächstes kommt. Mehr passiert nicht
        let fin = self.link.finished;
        let done = fin > std::mem::replace(&mut self.sg.finished, fin) && self.runner.started.is_some() && self.runner.started == self.job_id();
        let step = self.runner.job.as_ref().map_or(0, |j| j.step);
        if done && step == 1 {
            self.log(self.tx.t("lst.millDone"));
        } else if done && step == 2 {
            self.log(self.tx.t("lst.laserDone"));
        }
        // Zweiseitig: Vorderseite fertig (mit Laser erst nach dessen Schritt)
        if done && step != 1 && self.two_loaded_side() == Some("front") {
            if let Some(s) = self.two_active() {
                self.log(self.tx.tv("two.frontDone", &[("turn", crate::twowin::turn_name(&self.tx, &s))]));
            }
        }
    }

    fn ask_frame(&mut self, ctx: &egui::Context) {
        let Some(a) = self.sg.ask.clone() else { return };
        let split = matches!(a.what, What::Split { .. });
        let gone = match &a.what {
            What::Disconnect => !self.link.connected(),
            What::Split { bed, .. } => *bed != self.project.active,
            _ => a.epoch != self.link.stops() || a.job != self.job_id() || self.link.has_job(),
        };
        if gone {
            self.sg.ask = None;
            if !split && a.what != What::Disconnect {
                self.log(self.tx.t("scl.cancelled"));
            }
            return;
        }
        if let Some(x) = self.sg.ask.as_mut() {
            x.new = false;
        }
        let t = |k: &str| self.tx.t(k);
        let cancel = || (self.tx.t("dlg.cancel"), true);
        let (title, text, buttons, no) = match &a.what {
            What::Stale { rebuild, .. } => {
                let mut b = vec![(t("job.staleOld"), false), (t("dlg.cancel"), !*rebuild)];
                if *rebuild {
                    b.push((t("job.staleRebuild"), true));
                }
                (t("job.staleTitle"), plain(&t("job.staleText")), b, 1)
            }
            What::Hand { text, .. } => (t("mag.title"), text.clone(), vec![cancel(), (t("mag.byHand"), false)], 0),
            What::First { text, .. } => (t("mag.title"), text.clone(), vec![(t("dlg.cancel"), false), (t("mag.firstGet"), true)], 0),
            What::Check { .. } => {
                let g = self.check_gate();
                if matches!(g, crate::checkwin::Gate::Running(_)) {
                    ctx.request_repaint_after(Duration::from_millis(200));
                }
                (t("jc.title"), crate::checkwin::summary(g, &self.tx).0, vec![cancel(), (t("jc.view"), false), (t("jc.anyway"), false)], 0)
            }
            What::Disconnect => (t("m.disconnect"), plain(&t("nat.disc.ask")), vec![cancel(), (t("m.disconnect"), false)], 0),
            What::Split { ask, .. } => (ask.title.clone(), ask.text.clone(), vec![cancel(), (ask.go.clone(), false)], 0),
        };
        let Some(hit) = question(ctx, "nat-start-ask", &title, &text, &buttons, no, a.new) else { return };
        self.sg.ask = None;
        if hit == no {
            return;
        }
        match a.what {
            What::Stale { go, .. } => {
                if hit == 0 {
                    self.accept_old();
                    self.go_from(go, false);
                } else {
                    // baut nur neu; Start ist danach wieder ein eigener Klick, auf der Seite, auf der man gerade ist
                    let page = self.st.page;
                    self.to_machine();
                    self.st.page = page;
                }
            }
            What::Hand { go, sure, .. } => {
                // unbestätigt: erst recht nicht glauben, was in der Spindel stecken soll – jeder Wechsel wird von Hand
                if !sure {
                    self.mag_now().set_in_spindle(-1.0);
                }
                self.go_from(go, true);
            }
            What::First { n, .. } => {
                self.atc_manual("get", n, ctx);
                self.sg.getting = self.tc.busy().then_some(n);
            }
            What::Check { go, hand } => {
                if hit == 1 {
                    self.check_show();
                    return;
                }
                if let Some(c) = self.sg.check.as_mut() {
                    c.ack = true;
                }
                self.go_from(go, hand);
            }
            What::Disconnect => self.disconnect_now(),
            What::Split { .. } => {
                self.sg.split_ok = true;
                self.to_machine();
            }
        }
    }

    /// Geteiltes Teil: erst fragen? true = jetzt nicht bauen (die Frage ist offen)
    pub(crate) fn split_ask_first(&mut self) -> bool {
        if self.sg.split_ok {
            return false;
        }
        let Some(ask) = crate::splitask::question(&self.project, &Settings::load(), &self.tx) else { return false };
        let bed = self.project.active;
        self.ask_now(What::Split { ask, bed });
        true
    }

    /// Klick auf „Trennen“: läuft etwas, erst fragen. Die Frage sperrt nichts – Stopp bleibt erreichbar
    pub(crate) fn disconnect_click(&mut self) {
        let moving = self.link.working() || self.link.has_job() || self.link.job.is_some() || self.busy_now().why().is_some() || self.runner.card_writing();
        if moving {
            self.ask_now(What::Disconnect);
        } else {
            self.disconnect_now();
        }
    }

    fn disconnect_now(&mut self) {
        // ein laufender Werkzeugwechsel endet mit; `close` hält die Maschine vorher an
        self.tc_on_stop();
        self.link.close();
        self.log(self.tx.t("m.disconnected"));
    }

    // ------------------------------------------------------------------ Vorführung ohne Maschine

    fn demo_start(&mut self, lines: Vec<String>, from: usize) {
        self.sg.demo = Some(Demo::new(lines, from, Instant::now()));
        self.log(self.tx.t("stream.simulated"));
        self.log(self.tx.t("stream.started"));
    }

    fn demo_frame(&mut self, ctx: &egui::Context) {
        let Some(d) = self.sg.demo.as_mut() else { return };
        let ev = d.tick(Instant::now());
        for e in ev {
            match e {
                Ev::ToolChange(note) => self.log(self.tx.tv("stream.toolChange", &[("note", note)])),
                Ev::Done => {
                    self.sg.demo = None;
                    self.log(self.tx.t("stream.finished"));
                }
            }
        }
        if self.sg.demo.as_ref().is_some_and(|d| !d.paused) {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    /// Stopp: beendet auch die Vorführung. true = es lief eine
    pub(crate) fn demo_stop(&mut self) -> bool {
        let ran = self.sg.demo.take().is_some();
        if ran {
            self.log(self.tx.t("stream.aborted"));
        }
        ran
    }

    pub(crate) fn demo_pause(&mut self) -> bool {
        let Some(d) = self.sg.demo.as_mut() else { return false };
        d.toggle(Instant::now());
        let k = if d.paused { "stream.paused" } else { "stream.resumed" };
        self.log(self.tx.t(k));
        true
    }
}

/// Abläufe gegen das Schein-GRBL (fakegrbl.rs) – nie eine echte Maschine
#[cfg(test)]
mod tests {
    use crate::fakegrbl::Board;
    use crate::mach::Link;
    use crate::run::{LoadIn, Pending, Phase, Runner};
    use crate::sdcard::To;
    use crate::texts::Texts;
    use std::time::{Duration, Instant};

    fn en() -> Texts {
        Texts::new("en")
    }
    /// X/Y/Z: 10 mm bis zum Nullpunkt der Maschine, Werkstück-Null bei −290/−190/−20
    fn setup() -> (Link, Board) {
        let (b, rd, wr) = Board::start([-280.0, -180.0, -5.0], [-290.0, -190.0, -20.0], Box::new(|_| false));
        let mut link = Link::default();
        link.attach(rd, wr);
        until(&mut link, |l| l.state == "Idle" && l.firmware.is_some() && l.wpos.is_some());
        (link, b)
    }
    fn until(link: &mut Link, done: impl Fn(&Link) -> bool) -> Vec<String> {
        let tx = en();
        let (t0, mut out) = (Instant::now(), vec![]);
        while !done(link) {
            assert!(t0.elapsed() < Duration::from_secs(10), "timeout in {}: {out:?}", link.state);
            out.extend(link.poll(&tx));
            std::thread::sleep(Duration::from_millis(5));
        }
        out
    }
    fn lines(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }
    fn load(r: &mut Runner, link: &mut Link, text: &str) {
        let inp = LoadIn { text, name: "x", mode: "mill", print: "p".into(), s_max: 1000.0, spin: Default::default(), rotary: false, step: 0 };
        assert!(r.load(link, inp, &en()).1.is_some());
    }
    fn frames(r: &mut Runner, link: &mut Link, done: impl Fn(&Runner, &Link) -> bool) -> Vec<String> {
        let tx = en();
        let (t0, mut out) = (Instant::now(), vec![]);
        while !done(r, link) {
            assert!(t0.elapsed() < Duration::from_secs(10), "timeout: {out:?}");
            out.extend(link.poll(&tx));
            out.extend(r.tick(link, &|| "p".into(), Instant::now(), &tx));
            std::thread::sleep(Duration::from_millis(5));
        }
        out
    }

    /// A2: in der Werkzeugwechsel-Pause darf man fahren und nullen, während des Laufs nie – und „Weiter“ erst, wenn die
    /// Handfahrt fertig ist. Danach stimmt die Zählung der „ok“ noch: der Job läuft vollständig zu Ende
    #[test]
    fn hand_moves_only_in_the_tool_change_pause() {
        let (mut link, b) = setup();
        b.sim.lock().unwrap().speed = 2.0;
        let job = lines("G21 G90\nG1 X20 F3000\nM0 (Tool 2)\nG1 X15 F3000\nG1 X20\nM5");
        link.start_job(job.clone()).unwrap();
        // läuft: nichts von Hand
        for l in ["$J=G21 G91 X1 F100", "G10 L20 P0 Z0", "$H", "G0 X0"] {
            assert_eq!(link.send(l), Err("job".into()), "{l}");
        }
        assert_eq!(link.jog_cancel(), Err("job".into()));
        until(&mut link, |l| l.tool_change.is_some() && l.state == "Idle" && l.hand_ok().is_ok());
        assert!(!b.lines().iter().any(|l| l.starts_with("G10") || l.starts_with("$J")), "{:?}", b.lines());
        // Pause: Nullpunkt und Jog gehen; sofort „Weiter“ nicht
        link.send("G10 L20 P0 Z0").unwrap();
        link.send("$J=G21 G91 X-8 F200").unwrap();
        assert!(link.hand_moving());
        assert_eq!(link.resume(), Err("wait".into()));
        until(&mut link, |l| l.state == "Jog");
        assert_eq!(link.resume(), Err("wait".into()));
        assert!(!b.lines().contains(&"G1 X15 F3000".to_string()), "{:?}", b.lines());
        // Jog-Abbruch geht auch in der Pause
        link.jog_cancel().unwrap();
        until(&mut link, |l| l.state == "Idle" && !l.hand_moving());
        link.resume().unwrap();
        until(&mut link, |l| l.last_done.is_some());
        assert_eq!(link.last_done, Some((6, 6)));
        assert!(!link.last_aborted && link.finished == 1);
        let got = b.lines();
        let at = |s: &str| got.iter().position(|l| l == s).unwrap_or_else(|| panic!("{s}: {got:?}"));
        assert!(at("$J=G21 G91 X-8 F200") < at("G1 X15 F3000"));
        assert!(link.send("G0 X0").is_ok(), "free again after the job");
        link.close_blocking();
    }

    /// Issue #26: Pause, wenn der Werkzeugwechsel schon als Nächstes dran ist – „Weiter“ fährt zu Ende und hält dann dort an
    #[test]
    fn pause_just_before_a_tool_change_goes_on() {
        let (mut link, b) = setup();
        b.sim.lock().unwrap().speed = 1.0;
        link.start_job(lines("G21 G90\nG1 X15 F300\nG0 Z16\nM5\nM0 (Tool 2)\nM3 S1000\nG1 X14\nM5")).unwrap();
        until(&mut link, |l| l.state == "Run");
        link.pause().unwrap();
        until(&mut link, |l| l.state.starts_with("Hold"));
        assert!(link.tool_change.is_none());
        b.sim.lock().unwrap().speed = 20.0;
        link.resume().unwrap();
        until(&mut link, |l| l.tool_change.is_some() && l.state == "Idle");
        assert!(!b.lines().iter().any(|l| l.starts_with("M3")), "{:?}", b.lines());
        link.resume().unwrap();
        until(&mut link, |l| l.last_done.is_some());
        assert!(!link.last_aborted && b.lines().contains(&"G1 X14".to_string()));
        link.close_blocking();
    }

    /// Mit „Pause“ angehalten (Vorschub-Halt): GRBL liest keine Zeilen – nichts von Hand, Stopp geht
    #[test]
    fn feed_hold_takes_no_hand_lines() {
        let (mut link, b) = setup();
        b.sim.lock().unwrap().speed = 1.0;
        link.start_job(lines("G21 G90\nG1 X15 F100\nG1 X20\nM5")).unwrap();
        until(&mut link, |l| l.state == "Run");
        link.pause().unwrap();
        assert!(link.hand_ok().is_err());
        until(&mut link, |l| l.state.starts_with("Hold"));
        assert_eq!(link.send("G10 L20 P0 X0"), Err("hold".into()));
        link.stop().unwrap();
        until(&mut link, |l| l.last_done.is_some());
        assert!(link.last_aborted && !b.lines().iter().any(|l| l.starts_with("G10")));
        link.close_blocking();
    }

    /// B3: über die Grenzen → Frage, nichts gesendet. Nein und Stopp beenden; „Trotzdem“ startet genau das Bestätigte
    #[test]
    fn beyond_the_limits_only_after_start_anyway() {
        let tx = en();
        let (mut link, b) = setup();
        let mut r = Runner::default();
        // X bis 400 im Werkstück: weit über den Verfahrweg (300)
        load(&mut r, &mut link, "G21 G90\nG0 X400 Y10\nM30");
        let ask = |r: &mut Runner, link: &mut Link| {
            assert!(r.click(link, "p", Some("0".into()), Instant::now(), &en()).is_empty());
            frames(r, link, |r, _| matches!(r.pending, Some(Pending { phase: Phase::LimitAsk { .. }, .. })) || !r.busy())
        };
        let sent = || b.lines().iter().any(|l| l.starts_with("G0 X400"));
        let out = ask(&mut r, &mut link);
        assert!(r.busy() && out.iter().any(|l| l.starts_with("⛔")), "{out:?}");
        assert_eq!(r.cancel(&mut link, &tx), vec![tx.t("scl.cancelled")]);
        assert!(r.limit_force(&mut link, "p", &tx).is_empty() && !sent());
        // Stopp, während die Frage offen ist
        ask(&mut r, &mut link);
        let _ = link.stop();
        assert_eq!(r.limit_force(&mut link, "p", &tx), vec![tx.t("scl.cancelled")]);
        std::thread::sleep(Duration::from_millis(80));
        assert!(!sent());
        until(&mut link, |l| l.state == "Idle");
        // inzwischen geht etwas anderes hinaus als in der Frage stand: kein Start
        ask(&mut r, &mut link);
        // (der Nullpunkt liegt jetzt 5 mm weiter rechts: der Job ginge noch weiter hinaus)
        b.sim.lock().unwrap().wco.iter_mut().for_each(|w| w[0] = -285.0);
        until(&mut link, |l| l.wpos.is_some_and(|p| (p[0] - 5.0).abs() < 1e-6));
        let out = r.limit_force(&mut link, "p", &tx);
        assert_eq!(out.last(), Some(&tx.t("scl.cancelled")), "{out:?}");
        assert!(!sent());
        // Trotzdem
        ask(&mut r, &mut link);
        let out = r.limit_force(&mut link, "p", &tx);
        assert_eq!(out, vec![format!("⚠ {}", tx.t("lim.forced")), tx.tv("m.jobStarted", &[("n", "3".into())])]);
        until(&mut link, |l| l.last_done.is_some());
        assert!(sent());
        link.close_blocking();
    }

    /// B2: `$C` einschalten, alle Zeilen prüfen, Fehler sammeln, Prüfmodus verlassen – die Lage bleibt, es zählt nicht als Job
    #[test]
    fn check_run_moves_nothing_and_collects_errors() {
        let tx = en();
        let (mut link, b) = setup();
        let mut r = Runner::default();
        // lang genug, dass der Lauf beim Nachsehen unten noch nicht fertig ist
        let long = format!("G21 G90\nG0 X10 Y10\nG999 X1\n{}M30", "G1 X20 F300\n".repeat(20_000));
        load(&mut r, &mut link, &long);
        let before = b.sim.lock().unwrap().pos;
        assert!(r.card_click(&mut link, "p", None, To::Check, Instant::now(), &tx).is_empty());
        let out = frames(&mut r, &mut link, |r, _| !r.busy());
        assert_eq!(out.last(), Some(&tx.t("chk.entering")), "{out:?}");
        // von jetzt an gilt die Verbindung als belegt: kein zweiter Start, keine Handzeile
        let hand = link.send("G0 X0");
        assert!(link.has_job() && hand.is_err() && r.live_floor(&link).is_none(), "{hand:?} {:?}", b.lines());
        until(&mut link, |l| l.check_done.is_some());
        assert_eq!(r.check_rx.take().unwrap().recv_timeout(Duration::from_secs(3)).unwrap(), Ok(20_004));
        let v = link.check_done.take().unwrap();
        let (_, rep) = crate::chkrun::finished(&v, &r.check_origin, None, &tx);
        assert_eq!((rep.count, rep.left, rep.list[0].line, rep.list[0].code), (1, true, 2, 20), "{rep:?}");
        assert!(!link.has_job() && link.finished == 0 && link.last_done.is_none() && r.started.is_none());
        assert_eq!(b.sim.lock().unwrap().pos, before);
        assert_eq!(b.lines().iter().filter(|l| *l == "$C").count(), 2, "{:?}", b.lines());
        // eine Zeile, die im Prüfmodus etwas verstellen würde: gar nicht erst einschalten
        until(&mut link, |l| l.state == "Idle");
        load(&mut r, &mut link, "G21 G90\nG10 L20 P1 X0\nM30");
        assert!(r.card_click(&mut link, "p", None, To::Check, Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, |r, _| !r.busy());
        let e = r.check_rx.take().unwrap().recv_timeout(Duration::from_secs(3)).unwrap().unwrap_err();
        assert!(crate::chkrun::why(&e, &r.check_origin, &r.job.as_ref().unwrap().lines, &tx).contains(&tx.t("chk.why.offset")), "{e}");
        assert_eq!(b.lines().iter().filter(|l| *l == "$C").count(), 2);
        link.close_blocking();
    }

    /// Ein Fortschritt, der das Ende seines Jobs überholt hat, macht keinen neuen Job daraus: der nächste lässt sich laden
    #[test]
    fn a_late_progress_starts_no_job() {
        let tx = en();
        let (mut link, _b) = setup();
        let mut r = Runner::default();
        let late = r#"{"sent":5,"acked":5,"total":10,"paused":true,"stopping":true}"#;
        for done in [r#"{"aborted":true,"reason":"stopped","acked":5,"total":10}"#, r#"{"aborted":false,"acked":10,"total":10,"check":{}}"#] {
            link.tell("machine-job-done", done);
            link.tell("machine-job-progress", late);
            link.poll(&tx);
            assert!(link.job.is_none() && !link.has_job(), "{done}");
            load(&mut r, &mut link, "G21 G90\nG0 X12 Y12\nM30");
        }
        // ein echter Job danach meldet sich wie immer, und sein erster Fortschritt gilt nie als später vom Job davor
        assert!(r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, |r, l| {
            assert!(r.runs == 0 || l.finished == 1 || l.ended.is_none());
            l.finished == 1
        });
        assert!(!link.has_job() && link.job.is_none() && link.last_done == Some((3, 3)), "{:?}", link.last_done);
        link.close_blocking();
    }

    /// Probelauf: nur die Fahrten gehen hinaus, erst nach der eigenen Liste, und er zählt nirgends als Job
    #[test]
    fn a_dry_run_moves_without_the_tool_and_counts_nowhere() {
        let tx = en();
        let (mut link, b) = setup();
        let mut r = Runner::default();
        load(&mut r, &mut link, "G21 G90 G54\nG0 Z18\nM3 S9000\nG4 P2\nG0 X12 Y12\nG1 Z-1 F300\nG1 X20 F900\nM8\nM0 (Werkzeugwechsel)\nG0 Z18\nM5\nM30");
        // die Liste kommt auch, wenn die gewöhnliche abgeschaltet ist
        assert!(r.card_click(&mut link, "p", Some("0".into()), To::Dry, Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, |r, _| matches!(&r.pending, Some(p) if matches!(&p.phase, Phase::Checklist { kind, .. } if kind == "dry")));
        assert!(r.confirm(&mut link, "p", &tx).is_empty() && !link.has_job());
        if let Some(Phase::Checklist { ticks, .. }) = r.pending.as_mut().map(|p| &mut p.phase) {
            ticks.fill(true);
        }
        assert_eq!(r.confirm(&mut link, "p", &tx), vec![tx.tv("dry.started", &[("n", "7".into())])]);
        assert!(link.dry && !link.real_job() && r.started.is_none() && r.runs == 0);
        until(&mut link, |l| l.last_done.is_some());
        let l = b.lines();
        let at = l.iter().position(|l| l == "M5 S0").unwrap();
        assert_eq!(l[at..at + 7], ["M5 S0", "M9", "G17 G21 G90 G94", "G0 Z18", "G21 G90", "G0 X12 Y12", "G1 X20 F900"].map(String::from));
        assert!(!l.iter().any(|l| l.contains("M3") || l.contains("M8") || l.contains("Z-1")), "{l:?}");
        assert_eq!((link.finished, r.abort_line(&link)), (0, None));
        // ein Programm, das sich nicht ohne Werkzeug abfahren lässt: nichts geht hinaus
        until(&mut link, |l| l.state == "Idle");
        load(&mut r, &mut link, "G21 G90\nG92 X0\nG0 X5\nM30");
        r.card_click(&mut link, "p", None, To::Dry, Instant::now(), &tx);
        let out = frames(&mut r, &mut link, |r, _| !r.busy());
        assert_eq!(out.last(), Some(&tx.tv("dry.noLine", &[("n", "2".into()), ("line", "G92 X0".into())])), "{out:?}");
        // danach zählt ein gewöhnlicher Job wieder
        load(&mut r, &mut link, "G21 G90\nG0 X12\nM30");
        r.click(&mut link, "p", Some("0".into()), Instant::now(), &tx);
        frames(&mut r, &mut link, |_, l| l.finished == 1);
        assert!(!link.dry && r.started.is_some() && r.runs == 1);
        link.close_blocking();
    }

    /// Stopp während des Prüf-Laufs wirkt sofort
    #[test]
    fn stop_ends_a_check_run() {
        let tx = en();
        let (mut link, b) = setup();
        let mut r = Runner::default();
        // lang genug, dass die simulierte Steuerung vor dem Stopp nie fertig ist (im Prüfmodus fährt sie nichts)
        let long = format!("G21 G90\n{}M30", "G1 X1 F300\n".repeat(400_000));
        load(&mut r, &mut link, &long);
        assert!(r.card_click(&mut link, "p", None, To::Check, Instant::now(), &tx).is_empty());
        frames(&mut r, &mut link, |r, _| !r.busy());
        until(&mut link, |l| l.job.is_some());
        link.stop().unwrap();
        until(&mut link, |l| l.check_done.is_some() && !l.has_job());
        assert_eq!(link.check_done.as_ref().unwrap()["aborted"], true);
        assert!(b.lines().contains(&"<0x18>".to_string()));
        assert!(b.lines().len() < 400_000);
        link.close_blocking();
    }

    /// A8: meldet die Steuerung Zoll ($13=1), kommt die Warnung – einmal, nicht bei jedem `$$`
    #[test]
    fn inch_reports_are_said_once() {
        let tx = en();
        let (mut link, b) = setup();
        b.sim.lock().unwrap().settings.push_str("$13=1\r\n");
        let mut all = vec![];
        for _ in 0..2 {
            let id = link.read_settings().unwrap();
            all.extend(until(&mut link, |l| l.settings_answered(id)));
            link.end_read();
        }
        assert_eq!(all.iter().filter(|l| **l == tx.t("unit.board13")).count(), 1, "{all:?}");
        b.sim.lock().unwrap().settings = crate::fakegrbl::DEFAULT_SETTINGS.replace("$32=0", "$13=0\r\n$32=0");
        let id = link.read_settings().unwrap();
        let out = until(&mut link, |l| l.settings_answered(id));
        assert!(!out.contains(&tx.t("unit.board13")));
        link.close_blocking();
    }
}
