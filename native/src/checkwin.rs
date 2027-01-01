//! FENSTER „AUFTRAG PRÜFEN“ und was der Start davon wissen will. Gerechnet wird in jobcheck.rs in einem eigenen Faden.
//! Geprüft wird von selbst, sobald ein Auftrag zur Maschine geht (Fräse, Laser, Plasma), oder auf Knopfdruck im Reiter
//! „Auftrag“. Das Fenster sperrt nichts und startet nichts: Stopp bleibt erreichbar, Start ist immer ein eigener Klick.
use crate::jobcheck::{self, Item, Note, Report, Say, State};
use crate::texts::{plain, Texts};
use crate::theme::{self, Btn, Slot, DANGER, DIM, MUTED, SUCCESS, TEXT, WARNING, W};
use crate::App;
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};

/// Eine Prüfung, laufend oder fertig
pub struct Check {
    /// Job, zu dem sie gehört (None = die Zeichnung, nichts geladen)
    pub job: Option<u64>,
    name: String,
    text: Arc<String>,
    rx: mpsc::Receiver<Option<Report>>,
    pub report: Option<Report>,
    /// die Rechnung ist ohne Ergebnis ausgestiegen
    failed: bool,
    /// Prüfung der Zeichnung (drawlook.rs); nur bei Aufträgen aus der Zeichnung
    draw_rx: Option<mpsc::Receiver<crate::drawlook::Look>>,
    draw: Option<crate::drawlook::Look>,
    /// „gelesen“ in der Start-Checkliste bzw. „Trotzdem weiter“
    pub ack: bool,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicU32>,
}
impl Drop for Check {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Was der Start über den geladenen Job weiß
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gate {
    /// nicht geprüft (Drehbank, Plotter, zu groß) oder ohne Ergebnis
    Unknown,
    /// läuft noch, Prozent
    Running(u32),
    Found { bad: usize, warn: usize },
    Clean,
}
impl Gate {
    /// muss vor dem Start bestätigt werden
    pub fn ask(self) -> bool {
        matches!(self, Gate::Running(_) | Gate::Found { .. })
    }
    /// fragt auch ohne Start-Checkliste nach: nur bei einer Gefahr oder solange noch gerechnet wird
    pub fn stops(self) -> bool {
        matches!(self, Gate::Running(_) | Gate::Found { bad: 1.., .. })
    }
}

impl Check {
    /// Antwort: Die Prüfung der Zeichnung ist gerade fertig geworden
    fn poll(&mut self) -> bool {
        let got = self.draw_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        let new = got.is_some();
        if new {
            (self.draw, self.draw_rx) = (got, None);
        }
        self.poll_job();
        new
    }
    fn poll_job(&mut self) {
        if self.report.is_some() || self.failed {
            return;
        }
        match self.rx.try_recv() {
            Ok(Some(r)) => {
                // „gelesen“ galt der laufenden Prüfung, nicht dem, was sie jetzt gefunden hat
                self.ack = false;
                self.report = Some(r);
            }
            Ok(None) | Err(mpsc::TryRecvError::Disconnected) => self.failed = true,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }
    fn running(&self) -> bool {
        self.report.is_none() && !self.failed
    }
    fn gate(&self) -> Gate {
        match &self.report {
            Some(r) => match (r.count(State::Bad), r.count(State::Warn)) {
                (0, 0) => Gate::Clean,
                (bad, warn) => Gate::Found { bad, warn },
            },
            None if self.failed => Gate::Unknown,
            None => Gate::Running(self.done.load(Ordering::Relaxed) / 10),
        }
    }
    #[cfg(test)]
    pub(crate) fn with(job: u64, report: Option<Report>) -> (Check, mpsc::Sender<Option<Report>>) {
        let (tx, rx) = mpsc::channel();
        (Check { job: Some(job), name: String::new(), text: Arc::default(), rx, report, failed: false, draw_rx: None, draw: None, ack: false, stop: Arc::default(), done: Arc::default() }, tx)
    }
}

/// Arten, die geprüft werden
pub fn checked(mode: &str) -> bool {
    matches!(mode, "mill" | "laser" | "plasma")
}

/// Farbe, Zeichen und Textschlüssel eines Ergebnisses
pub fn look(s: State) -> (Color32, &'static str, &'static str) {
    match s {
        State::Bad => (DANGER, "⚠", "jc.state.bad"),
        State::Warn => (WARNING, "⚠", "jc.state.warn"),
        State::Ok => (SUCCESS, "✓", "jc.state.ok"),
        State::Skip => (DIM, "–", "jc.state.skip"),
    }
}

/// Satz zu einer Stelle, ohne die Zeilennummer
fn note_text(n: &Note, tx: &Texts) -> String {
    match &n.say {
        Say::Text(t) => plain(t),
        // Kennungen von Material und Haken → Namen
        Say::Key(k @ "jc.load.mat", p) => {
            let named = p.iter().map(|(n, v)| (*n, match *n {
                "mat" => tx.t(&format!("tl.mat.{v}")),
                "for" => v.split(',').map(|g| crate::catalogwin::group_name(g, tx)).collect::<Vec<_>>().join(", "),
                _ => v.clone(),
            }));
            tx.tv(k, &named.collect::<Vec<_>>())
        }
        Say::Key(k, p) => {
            let t = tx.tv(k, p);
            // die Hinweise zu den Schnittwerten kennen nur das Werkzeug aus der Bibliothek: hier davor, um welches es geht
            if k.starts_with("load.warn.") {
                return format!("{} {t}", tx.tv("jc.load.of", p));
            }
            t
        }
    }
}

/// Zusammenfassung über der Liste bzw. in der Start-Checkliste
pub fn summary(g: Gate, tx: &Texts) -> (String, Color32) {
    match g {
        Gate::Unknown => (tx.t("jc.sum.none"), MUTED),
        Gate::Running(p) => (tx.tv("jc.sum.running", &[("p", p.to_string())]), MUTED),
        Gate::Clean => (tx.t("jc.sum.ok"), SUCCESS),
        Gate::Found { bad: 0, warn } => (tx.tv("jc.sum.warn", &[("n", warn.to_string())]), WARNING),
        Gate::Found { bad, warn } => (tx.tv("jc.sum.bad", &[("b", bad.to_string()), ("n", warn.to_string())]), DANGER),
    }
}

impl App {
    /// Prüfung in einem eigenen Faden anfangen; None = diese Art wird nicht geprüft
    fn check_run(&self, job: Option<u64>, name: &str, text: Arc<String>, own: bool, warnings: Vec<String>, nut: Vec<String>) -> Option<Check> {
        let mode = self.project.bed_mode(self.project.active).to_string();
        if !checked(&mode) || text.len() as u64 > crate::simtab::MAX_TEXT {
            return None;
        }
        let snap = self.work_snap();
        let (dtx, draw_rx) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        let (stop, done) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let (s, d, ctx) = (stop.clone(), done.clone(), self.sim.ctx.clone());
        let text2 = text.clone();
        let ok = std::thread::Builder::new().name("job-check".into()).spawn(move || {
            let (st, t, carve) = (&snap.settings, &snap.tx, snap.carve_in());
            let libs = crate::libdata::Libs::load(st, t);
            let ts = &libs.tools.settings;
            let num = |k: &str| ts[k].as_f64().unwrap_or(0.0);
            let material = ts["material"].as_str().unwrap_or("softwood").to_string();
            let rec = carve.tools.iter().filter_map(|t| Some((t["id"].as_str()?.to_string(), libs.calc_cut(t, &material)))).collect();
            let input = jobcheck::Input {
                text: text2.clone(),
                carve,
                rot: crate::simmatview::rot_plan(&crate::rpjob::rotary_load(st), &mode, true),
                bed: snap.project.bed,
                own,
                knife: crate::run::knife_text(t),
                deep: t.raw("stock.tooDeep").split('{').next().unwrap_or("").to_string(),
                warnings,
                nut,
                cutting: jobcheck::Cutting { material, rec, spindle_w: num("spindleW"), max_rpm: num("maxRpm") },
            };
            let ask = if own { snap.draw_ask(input.carve.thickness(&text2)) } else { None };
            // die Zeichnung zuerst: das geht schnell, der Materialabtrag dauert
            if let Some(a) = &ask {
                let _ = dtx.send(crate::drawlook::run(a));
            }
            drop(dtx);
            let _ = tx.send(jobcheck::run(&input, &s, &d));
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
        ok.ok().map(|_| Check { job, name: name.to_string(), text, rx, report: None, failed: false, draw_rx: own.then_some(draw_rx), draw: None, ack: false, stop, done })
    }

    /// Den eben geladenen Job prüfen
    pub(crate) fn check_job(&mut self, name: &str, text: Arc<String>, own: bool, warnings: Vec<String>, nut: Vec<String>) {
        let job = self.runner.job.as_ref().map(|j| j.id);
        // die alte zuerst beenden, dann neu anfangen
        (self.sg.check, self.sg.check_free) = (None, None);
        self.sg.check = self.check_run(job, name, text, own, warnings, nut);
    }

    /// Vor dem Start: Jobs aus Fenstern, die selbst laden (lange Platte, Relief …), werden spätestens hier geprüft
    pub(crate) fn check_need(&mut self) {
        let Some(j) = self.runner.job.as_ref().filter(|j| checked(&j.mode)) else { return };
        if self.sg.check.as_ref().is_some_and(|c| c.job == Some(j.id)) {
            return;
        }
        let (name, text) = (j.name.clone(), j.lines.join("\n"));
        let nut = self.sg.nut.as_ref().filter(|n| n.0 == j.id).map(|n| n.1.clone()).unwrap_or_default();
        self.check_job(&name, Arc::new(text), false, vec![], nut);
    }

    /// Stand der Prüfung für den geladenen Job
    pub(crate) fn check_gate(&self) -> Gate {
        let job = self.runner.job.as_ref().map(|j| j.id);
        self.sg.check.as_ref().filter(|c| job.is_some() && c.job == job).map_or(Gate::Unknown, Check::gate)
    }

    /// Knopf „Auftrag prüfen“: G-Code der Zeichnung machen und prüfen. Lädt nichts und schickt nichts
    /// (im Hintergrund, bgjob.rs). Zurück kommt, was gleich zu sagen ist; `log`: auch in die Konsole
    pub(crate) fn check_design(&mut self, log: bool) -> Vec<(bool, String)> {
        let snap = self.work_snap();
        self.shown_later("jc.btn", snap, |snap| snap.job().make(), move |app, _, made, shown| {
            shown.lines = app.check_made(made);
            if log {
                for (_, l) in shown.lines.clone() {
                    app.log(l);
                }
            }
        })
        .lines
    }

    fn check_made(&mut self, made: Result<crate::gcode::Made, crate::gcode::Refusal>) -> Vec<(bool, String)> {
        let (text, warnings, nut) = match made {
            Ok(m) => match m.gcode {
                Some(t) => (t, m.warnings, m.nut),
                None => return vec![(true, plain(&m.none))],
            },
            Err(r) => return vec![(true, self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]))],
        };
        // ist genau dieser Auftrag geladen und geprüft, bleibt es bei der Prüfung (samt „gelesen“)
        self.sg.check_free = None;
        if self.sg.check.as_ref().is_none_or(|c| *c.text != text) {
            let name = self.tx.t("sim.currentDesign");
            self.sg.check_free = self.check_run(None, &name, Arc::new(text), true, warnings, nut);
            if self.sg.check_free.is_none() {
                return vec![(true, self.tx.t("jc.sum.none"))];
            }
        }
        self.sg.check_open = true;
        vec![]
    }

    /// Fenster mit der Prüfung des geladenen Jobs
    pub(crate) fn check_show(&mut self) {
        self.sg.check_free = None;
        self.sg.check_open = true;
    }

    pub(crate) fn check_poll(&mut self) {
        if let Some(c) = self.sg.check_free.as_mut() {
            c.poll();
        }
        // geht der Auftrag zur Maschine, steht es auch in der Konsole
        let said = self.sg.check.as_mut().and_then(|c| if c.poll() { crate::drawlook::note(c.draw.as_ref()?, &self.tx) } else { None });
        if let Some(t) = said {
            self.log(t);
        }
    }

    pub(crate) fn check_window(&mut self, ctx: &egui::Context) {
        if !self.sg.check_open {
            return;
        }
        let Some(c) = self.sg.check_free.as_ref().or(self.sg.check.as_ref()) else {
            self.sg.check_open = false;
            return;
        };
        if c.running() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let (tx, icons) = (&self.tx, &mut self.icons);
        let (mut open, mut close, mut show, mut place) = (true, false, None, None);
        theme::window(tx.t("jc.title")).id(egui::Id::unique("nat-jobcheck")).open(&mut open).collapsible(false).default_width(540.0).show(ctx, |ui| {
            let (mut s, mut col) = summary(c.gate(), tx);
            let seen = c.draw.as_ref().and_then(|d| d.list.as_ref()).map_or(0, |l| l.len());
            if c.gate() == Gate::Clean && seen > 0 {
                (s, col) = (tx.tv("dc.sum", &[("n", seen.to_string())]), WARNING);
            }
            ui.add(egui::Label::new(RichText::new(s).font(theme::font(13.0, W::Semi)).color(col)).wrap());
            let skipped = c.report.as_ref().map_or(0, |r| r.count(State::Skip));
            if skipped > 0 {
                ui.label(RichText::new(tx.tv("jc.sum.skipped", &[("n", skipped.to_string())])).font(theme::font(11.0, W::Regular)).color(TEXT));
            }
            if let Gate::Running(p) = c.gate() {
                ui.add(egui::ProgressBar::new(p as f32 / 100.0).desired_height(6.0));
            }
            ui.add(egui::Label::new(RichText::new(tx.t("jc.hint")).font(theme::font(10.0, W::Regular)).color(MUTED)).wrap());
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(crate::theme::room(ctx).height() * 0.6).show(ui, |ui| {
                // das Wichtigste zuerst; gleiche Stufe in der festen Reihenfolge
                let mut list: Vec<&Item> = c.report.iter().flat_map(|r| &r.items).collect();
                list.sort_by_key(|i| std::cmp::Reverse(i.state));
                for i in list {
                    if let Some(l) = item_row(ui, i, tx) {
                        show = Some(l);
                    }
                }
                if let Some(d) = &c.draw {
                    ui.separator();
                    place = crate::drawlook::rows(ui, d, tx);
                }
            });
            ui.add_space(6.0);
            close = theme::text_button(ui, icons, Btn::Secondary, Slot::Flow(egui::vec2(110.0, 28.0)), None, &tx.t("dlg.close"), true).clicked();
        });
        let place = place.and_then(|k| c.draw.as_ref()?.list.as_ref()?.get(k).cloned());
        let picked = show.map(|l| (l, c.name.clone(), c.text.clone()));
        if close || !open {
            self.sg.check_open = false;
        }
        if let Some((f, ids)) = place {
            self.draw_show(&f, &ids);
        }
        if let Some((l, name, text)) = picked {
            self.sim_load_text(&name, text);
            self.sim_line_soon(l);
            self.st.page = crate::shell::Page::Sim;
        }
    }
}

/// Ein Punkt der Liste, zum Aufklappen; Antwort: angeklickte Zeile
fn item_row(ui: &mut egui::Ui, i: &Item, tx: &Texts) -> Option<u32> {
    let (col, mark, state) = look(i.state);
    let mut hit = None;
    let id = ui.make_persistent_id(("jobcheck", i.id, i.state));
    let head = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, i.state >= State::Warn).show_header(ui, |ui| {
        ui.label(RichText::new(mark).color(col));
        ui.label(RichText::new(tx.t(&format!("jc.{}.title", i.id))).font(theme::font(11.5, W::Semi)).color(TEXT));
        ui.label(RichText::new(tx.t(state)).font(theme::font(9.8, W::Regular)).color(col));
    });
    head.body(|ui| {
        for n in &i.notes {
            ui.horizontal_wrapped(|ui| {
                if let Some(l) = n.line {
                    if ui.link(tx.tv("sim.warnLine", &[("n", (l + 1).to_string())])).on_hover_text(tx.t("jc.lineTip")).clicked() {
                        hit = Some(l);
                    }
                }
                ui.label(RichText::new(note_text(n, tx)).font(theme::font(10.6, W::Regular)).color(TEXT));
            });
        }
        if i.more > 0 {
            ui.label(RichText::new(tx.tv("jc.more", &[("n", i.more.to_string())])).color(MUTED));
        }
        let mut row = |head: &str, key: &str| {
            let mut job = egui::text::LayoutJob::default();
            let f = |w| egui::TextFormat { font_id: theme::font(10.2, w), color: MUTED, ..Default::default() };
            job.append(&tx.t(head), 0.0, f(W::Semi));
            job.append(&tx.t(&format!("jc.{}.{key}", i.id)), 5.0, f(W::Regular));
            ui.add(egui::Label::new(job).wrap());
        };
        row("jc.why", "why");
        if i.state >= State::Warn {
            row("jc.fix", "fix");
        }
        ui.add_space(4.0);
    });
    hit
}

/// Zeile in der Start-Checkliste: Ergebnis, „Ansehen“ und – wenn nötig – der Haken. true = „Ansehen“ geklickt
pub fn start_row(ui: &mut egui::Ui, g: Gate, ack: &mut bool, report: Option<&Report>, tx: &Texts) -> bool {
    let mut view = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let (s, col) = summary(g, tx);
        ui.add(egui::Label::new(RichText::new(s).strong().color(col)).wrap());
        for i in report.iter().flat_map(|r| &r.items).filter(|i| i.state >= State::Warn) {
            let (col, mark, _) = look(i.state);
            ui.label(RichText::new(format!("{mark} {}", tx.t(&format!("jc.{}.title", i.id)))).color(col));
        }
        if g != Gate::Unknown {
            view = ui.button(tx.t("jc.view")).clicked();
        }
        if g.ask() {
            crate::controls::check(ui, ack, tx.t(if matches!(g, Gate::Running(_)) { "jc.ackRunning" } else { "jc.ack" }));
        }
    });
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn report(s: State) -> Report {
        Report { items: vec![Item { id: "rapid", state: s, notes: vec![Note { say: Say::Key("sim.warn.rapid", vec![]), line: Some(4) }], more: 0 }] }
    }

    #[test]
    fn what_the_start_has_to_confirm() {
        for (s, ask, stops) in [(State::Ok, false, false), (State::Skip, false, false), (State::Warn, true, false), (State::Bad, true, true)] {
            let g = Check::with(1, Some(report(s))).0.gate();
            assert_eq!((g.ask(), g.stops()), (ask, stops), "{s:?}");
        }
        // „gelesen“ während des Rechnens gilt nicht für das, was dann gefunden wird
        let (mut c, tx) = Check::with(1, None);
        assert!(c.gate().ask() && c.gate().stops());
        c.ack = true;
        tx.send(Some(report(State::Bad))).unwrap();
        c.poll();
        assert!(!c.ack && c.gate() == Gate::Found { bad: 1, warn: 0 });
        // ohne Ergebnis ausgestiegen: nicht „in Ordnung“
        let (mut c, tx) = Check::with(1, None);
        drop(tx);
        c.poll();
        assert_eq!(c.gate(), Gate::Unknown);
    }

    /// Ohne Start-Checkliste: eine Gefahr hält den Start auf, bis sie bestätigt ist; ein Stopp beendet die Frage
    #[test]
    fn a_danger_stops_the_start_without_the_checklist() {
        let mut t = crate::slots::tests::app();
        let b = t.connect("/dev/cu.check");
        t.app.checklist_store(false);
        t.app.load_gcode_text("x", "G21\nG90\nM3 S1000\nG0 Z5\nG0 X10 Y10\nG1 Z-1 F600\nG0 X20\nG0 Z5\nM5\n".into(), true);
        let id = t.app.runner.job.as_ref().unwrap().id;
        assert_eq!(t.app.sg.check.as_ref().unwrap().job, Some(id));
        let t0 = Instant::now();
        while matches!(t.app.check_gate(), Gate::Running(_)) {
            assert!(t0.elapsed() < Duration::from_secs(20));
            t.app.check_poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(t.app.check_gate().stops(), "{:?}", t.app.sg.check.as_ref().unwrap().report);
        let sent = |b: &crate::fakegrbl::Board| b.lines().iter().any(|l| l.starts_with("G1"));
        t.app.start_click();
        t.run_for(300);
        assert!(!t.app.runner.busy() && !t.app.link.has_job() && !sent(&b));
        // Stopp: die Frage gilt nicht mehr, gesendet ist nichts
        t.app.link.stop().unwrap();
        let ctx = t.ctx.clone();
        ctx.run_ui(Default::default(), |ui| t.app.sg_frame(ui.ctx())).textures_delta.clear();
        let said = t.app.tx.t("scl.cancelled");
        assert!(t.app.st.log.iter().any(|l| format!("{l:?}").contains(&said)));
        assert!(!sent(&b));
        // die Zeichnung zu prüfen, ändert nichts am Ergebnis des geladenen Jobs
        t.app.check_design(false);
        assert!(t.app.check_gate().stops());
        // bestätigt: der Start geht weiter (liest $$)
        t.app.sg.check.as_mut().unwrap().ack = true;
        t.until("idle", |a| a.link.state == "Idle" && a.busy_text().is_none());
        t.app.start_click();
        assert!(t.app.runner.busy());
    }

    /// Das Fenster zeigt jeden Punkt in jeder Sprache, ohne fehlende Texte
    #[test]
    fn the_window_draws() {
        let mut t = crate::slots::tests::app();
        let items = jobcheck::IDS.iter().zip([State::Bad, State::Warn, State::Ok, State::Skip].iter().cycle()).map(|(id, s)| Item { id, state: *s, notes: vec![], more: 2 }).collect();
        t.app.sg.check = Some(Check::with(1, Some(Report { items })).0);
        t.app.sg.check_open = true;
        let ctx = t.ctx.clone();
        theme::apply(&ctx);
        for (l, _) in crate::texts::LANGS {
            t.app.tx = Texts::new(l);
            for k in ["jc.title", "jc.hint", "jc.state.bad", "jc.sum.bad", "jc.more", "hb.jobcheck.body"] {
                assert!(t.app.tx.has_key(k), "{l} {k}");
            }
            for _ in 0..2 {
                ctx.run_ui(Default::default(), |ui| t.app.check_window(ui.ctx())).textures_delta.clear();
            }
            assert!(t.app.sg.check_open);
        }
        // Zeile in der Start-Checkliste
        for (g, r) in [(Gate::Unknown, None), (Gate::Running(40), None), (Gate::Clean, None), (Gate::Found { bad: 1, warn: 0 }, Some(report(State::Bad)))] {
            ctx.run_ui(Default::default(), |ui| {
                let mut ack = false;
                assert!(!start_row(ui, g, &mut ack, r.as_ref(), &t.app.tx) && !ack);
            })
            .textures_delta
            .clear();
        }
    }
}
