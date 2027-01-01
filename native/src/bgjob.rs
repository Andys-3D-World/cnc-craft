//! LANGE RECHNUNGEN, OHNE DASS DAS FENSTER STEHT (große Befehle der Zeichnung, „Zur Maschine“, Simulation, Kosten …):
//! gerechnet wird mit einer Kopie in einem eigenen Faden, immer nur eine Sache auf einmal. Kleine Fälle sind fertig, bevor
//! das Bild gezeichnet wird; dauert es länger, steht ein kleines Wartefenster da und alles andere bleibt bedienbar – auch
//! Stopp an einer laufenden Maschine.
//! Das Ergebnis zählt nur, wenn es noch passt (`At`): dieselbe Zeichnung, dasselbe Bett, dieselbe Maschine, derselbe
//! geladene Job. Solange „Zur Maschine“ rechnet, startet nichts: geladen ist da noch der alte Job.
use crate::editcmd::{Msg, Sel};
use crate::gcode::Job;
use crate::latest::{patience, SHOW};
use crate::project::Project;
use crate::settings::Settings;
use crate::texts::Texts;
use crate::App;
use eframe::egui;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// Was nach der Rechnung im Fenster zu tun ist
pub type Done = Box<dyn FnOnce(&mut App) + Send>;

/// Stand, zu dem eine Rechnung gehört
#[derive(Clone, Debug, PartialEq)]
struct At {
    rev: u64,
    bed: usize,
    laser_step: bool,
    back: bool,
    slot: usize,
    job: Option<u64>,
}

struct Work {
    label: String,
    started: Instant,
    at: At,
    /// daraus wird der Job zum Starten: bis dahin darf nichts starten
    job: bool,
    rx: Receiver<Done>,
}

#[derive(Default)]
pub struct Works {
    now: Option<Work>,
    /// zum Wecken des Fensters, seit dem ersten Bild da
    ctx: Option<egui::Context>,
    /// Hinweise einer Rechnung für den Reiter „Auftrag“, sobald sie fertig ist
    pub(crate) shown: Option<crate::jobtab::Shown>,
}

/// Alles, was ein Auftrag zum Rechnen braucht, losgelöst vom Fenster
pub(crate) struct Snap {
    pub project: Project,
    pub settings: Settings,
    pub tx: Texts,
    pub grbl: Option<HashMap<String, String>>,
    pub firmware: Option<String>,
}
impl Snap {
    pub fn job(&self) -> Job<'_> {
        Job { project: &self.project, settings: &self.settings, tx: &self.tx, grbl: self.grbl.as_ref() }
    }
}

/// Kennungen ab hier in einer anderen Reihe zählen: der Faden zählt seine woanders weiter
pub(crate) fn other_row(seed: u64) -> u64 {
    seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1
}

impl App {
    /// Zeichnung, Einstellungen und Werte der verbundenen Maschine von jetzt
    pub(crate) fn work_snap(&self) -> Snap {
        let on = self.link.connected();
        Snap {
            project: self.project.clone(),
            settings: Settings::load(),
            tx: self.tx.clone(),
            grbl: on.then(|| self.link.settings.clone()),
            firmware: if on { self.link.firmware.clone() } else { None },
        }
    }

    fn work_at(&self) -> At {
        let p = &self.project;
        At { rev: p.beds.rev(), bed: p.active, laser_step: p.laser_step(), back: p.back_shown(p.active), slot: self.slots.n, job: self.runner.job.as_ref().map(|j| j.id) }
    }

    /// `calc` rechnet im Hintergrund, seine Antwort läuft danach hier. true = rechnet noch, wenn diese Funktion zurückkommt.
    /// Läuft schon eine andere Rechnung, passiert nichts außer einem Hinweis
    pub(crate) fn work(&mut self, label: String, job: bool, calc: impl FnOnce() -> Done + Send + 'static) -> bool {
        if let Some(w) = &self.st.models.works.now {
            self.log(self.tx.tv("nat.work.busy", &[("what", w.label.clone())]));
            return false;
        }
        let (send, rx) = channel();
        let ctx = self.st.models.works.ctx.clone();
        let wake = ctx.clone();
        let run = move || {
            let _ = send.send(calc());
            if let Some(c) = wake {
                c.request_repaint();
            }
        };
        let _ = std::thread::Builder::new().name("work".into()).stack_size(8 << 20).spawn(run);
        self.work_put(label, job, rx);
        self.work_fetch(patience());
        let slow = self.st.models.works.now.is_some();
        if let Some(c) = ctx.filter(|_| slow) {
            c.request_repaint();
        }
        slow
    }

    fn work_put(&mut self, label: String, job: bool, rx: Receiver<Done>) {
        self.st.models.works.now = Some(Work { label, started: Instant::now(), at: self.work_at(), job, rx });
    }

    /// Fertiges übernehmen; `wait` = so lange darauf warten
    fn work_fetch(&mut self, wait: Duration) {
        let Some(w) = &self.st.models.works.now else { return };
        let got = match w.rx.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => return,
            Ok(d) => Some(d),
            // der Faden ist ohne Antwort weg
            Err(RecvTimeoutError::Disconnected) => None,
        };
        let Some(w) = self.st.models.works.now.take() else { return };
        match got {
            Some(done) if w.at == self.work_at() => done(self),
            Some(_) => self.log(self.tx.tv("nat.work.changed", &[("what", w.label)])),
            None => self.log(self.tx.tv("nat.work.broken", &[("what", w.label)])),
        }
    }

    /// Nur für die Ansichten zum Anschauen (`CNC_NATIVE_SHOW`): auf das Ergebnis warten
    pub(crate) fn look_wait(&mut self) {
        self.work_fetch(Duration::from_secs(600));
    }
    pub(crate) fn look_simulate(&mut self) {
        let now = self.simulate_gcode();
        self.look_wait();
        for (_, l) in self.st.models.works.shown.take().unwrap_or(now).lines {
            eprintln!("{l}");
        }
    }

    /// Abbrechen, oder ein anderes Projekt geht auf: das Ergebnis wird nicht mehr gebraucht
    pub(crate) fn work_stop(&mut self) {
        if let Some(w) = self.st.models.works.now.take() {
            self.log(format!("{}: {}", w.label, self.tx.t("nat.step.cancelled")));
        }
    }

    /// eine Rechnung für „Zur Maschine“, die nicht fertig wird, bis der Test antwortet
    #[cfg(test)]
    pub(crate) fn work_hang(&mut self) -> std::sync::mpsc::Sender<Done> {
        let (send, rx) = channel();
        self.work_put("Test".into(), true, rx);
        send
    }

    /// rechnet noch etwas?
    #[cfg(test)]
    pub(crate) fn working(&self) -> bool {
        self.st.models.works.now.is_some()
    }

    /// Warum Start noch warten muss: der neue Job wird gerade gerechnet, geladen ist noch der alte. Ein Job, der schon läuft
    /// oder Pause hat, ist nicht gemeint: seine Knöpfe bleiben, wie sie sind
    pub(crate) fn work_start_wait(&self) -> Option<String> {
        if self.link.has_job() || self.link.job.is_some() {
            return None;
        }
        self.st.models.works.now.as_ref().filter(|w| w.job).map(|_| self.tx.t("nat.work.start"))
    }

    /// Jedes Bild
    pub(crate) fn work_frame(&mut self, ctx: &egui::Context) {
        self.st.models.works.ctx.get_or_insert_with(|| ctx.clone());
        self.work_fetch(Duration::ZERO);
        let Some(w) = &self.st.models.works.now else { return };
        ctx.request_repaint_after(Duration::from_millis(50));
        if w.started.elapsed() < SHOW {
            return;
        }
        let tx = &self.tx;
        let mut stop = false;
        crate::theme::window(tx.t("rlf.building")).id(egui::Id::unique("work-wait")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 90.0]).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{} · {} s", w.label, w.started.elapsed().as_secs()));
            });
            ui.label(tx.t("nat.work.wait"));
            if w.job {
                ui.label(tx.t("nat.work.start"));
            }
            stop = ui.button(tx.t("dlg.cancel")).clicked();
        });
        if stop {
            self.work_stop();
        }
    }

    /// Wie `edit_run`, aber lange Rechnungen halten das Fenster nicht an. Ändert sich die Zeichnung inzwischen, bleibt sie,
    /// wie sie ist, und die Konsole sagt es
    pub(crate) fn edit_later(&mut self, name: &str, f: impl FnOnce(&mut Vec<Value>, &mut Sel, &mut u64) -> Vec<Msg> + Send + 'static) {
        self.edit_later_as(crate::cmdsearch::label_of(&self.tx.t(&format!("tip.cmd.{name}"))).0, f);
    }

    /// dasselbe mit eigenem Namen für das Wartefenster
    pub(crate) fn edit_later_as(&mut self, label: String, f: impl FnOnce(&mut Vec<Value>, &mut Sel, &mut u64) -> Vec<Msg> + Send + 'static) {
        let (mut shapes, mut sel, mut seed) = (self.project.shapes().to_vec(), self.ed.sel.clone(), self.ed.seed);
        let was = seed;
        let slow = self.work(label, false, move || {
            let msgs = f(&mut shapes, &mut sel, &mut seed);
            Box::new(move |app: &mut App| {
                app.edit_run(move |s, l, n| {
                    (*s, *l) = (shapes, sel);
                    if *n == was {
                        *n = seed;
                    }
                    msgs
                });
            })
        });
        if slow {
            self.ed.seed = other_row(self.ed.seed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots::tests::{app, T};
    use serde_json::json;
    use std::sync::mpsc::Sender;

    fn square(id: &str, x: f64) -> Value {
        json!({ "id": id, "type": "polyline", "closed": true, "x": x, "y": 100.0, "w": 80, "h": 60, "rotation": 0, "millingMode": "outside", "depth": -3,
            "points": [{ "x": x, "y": 100.0 }, { "x": x + 80.0, "y": 100.0 }, { "x": x + 80.0, "y": 160.0 }, { "x": x, "y": 160.0 }] })
    }
    fn said(t: &T, key: &str) -> usize {
        let want = t.app.tx.tv(key, &[("what", "Test".into())]);
        t.app.st.log.iter().filter(|l| l.contains(&want)).count()
    }
    /// a calculation that is still running; the answer comes when the test sends it
    fn running(t: &mut T, job: bool) -> Sender<Done> {
        let (send, rx) = channel();
        t.app.work_put("Test".into(), job, rx);
        t.app.work_fetch(Duration::ZERO);
        assert!(t.app.working(), "still running");
        send
    }
    fn add_log() -> Done {
        Box::new(|app| app.log("RESULT TAKEN".into()))
    }
    fn applied(t: &T) -> bool {
        t.app.st.log.iter().any(|l| format!("{l:?}").contains("RESULT TAKEN"))
    }

    #[test]
    fn nothing_starts_while_the_new_job_is_calculated() {
        let mut t = app();
        t.app.project.shapes_mut().push(square("a", 100.0));
        t.app.to_machine();
        let old = t.app.runner.job.as_ref().unwrap().id;
        assert!(t.app.start_blocked().is_none());
        let send = running(&mut t, true);
        assert_eq!(t.app.start_blocked(), Some(t.app.tx.t("nat.work.start")));
        t.app.start_click();
        assert!(t.app.sg.demo.is_none() && !t.app.runner.busy(), "the old job must not start");
        // the console joins the same line said twice in a row
        t.app.log("-".into());
        let n = said(&t, "nat.work.start");
        assert!(t.app.frame_ready().is_none() && said(&t, "nat.work.start") == n + 1, "and no frame around the old one");
        // a second click does not start a second calculation
        t.app.to_machine();
        assert_eq!((said(&t, "nat.work.busy"), t.app.runner.job.as_ref().unwrap().id), (1, old));
        send.send(add_log()).unwrap();
        t.app.work_frame(&t.ctx.clone());
        assert!(applied(&t) && t.app.start_blocked().is_none());
    }

    #[test]
    fn other_calculations_do_not_hold_the_start() {
        let mut t = app();
        t.app.project.shapes_mut().push(square("a", 100.0));
        t.app.to_machine();
        let _send = running(&mut t, false);
        assert!(t.app.start_blocked().is_none());
    }

    #[test]
    fn a_result_counts_only_for_the_same_drawing_bed_machine_and_job() {
        let change: [fn(&mut App); 4] = [
            |a| a.project.shapes_mut().push(square("b", 300.0)),
            |a| a.runner.job = None,
            |a| a.slots.n += 1,
            |a| {
                let bed = a.project.active;
                a.project.show_side(!a.project.back_shown(bed));
                a.project.set_laser_step(!a.project.laser_step());
            },
        ];
        for (i, c) in change.into_iter().enumerate() {
            let mut t = app();
            t.app.project.shapes_mut().push(square("a", 100.0));
            t.app.to_machine();
            let before = t.app.work_at();
            let send = running(&mut t, false);
            c(&mut t.app);
            if t.app.work_at() == before {
                // this bed has neither a second side nor a second step
                assert_eq!(i, 3);
                continue;
            }
            send.send(add_log()).unwrap();
            t.app.work_fetch(Duration::ZERO);
            assert!(!applied(&t) && said(&t, "nat.work.changed") == 1, "{i}: {:?}", t.app.st.log);
            assert!(!t.app.working());
        }
    }

    #[test]
    fn cancelled_or_broken_changes_nothing() {
        let mut t = app();
        let send = running(&mut t, true);
        t.app.work_stop();
        assert!(send.send(add_log()).is_err(), "nobody waits for it any more");
        assert!(t.app.start_blocked().is_some_and(|s| s != t.app.tx.t("nat.work.start")));
        drop(running(&mut t, true));
        t.app.work_frame(&t.ctx.clone());
        assert_eq!(said(&t, "nat.work.broken"), 1);
        assert!(!applied(&t) && !t.app.working());
    }

    /// the same command directly and through the background: same shapes, same selection, one step to undo
    #[test]
    fn a_command_gives_the_same_as_on_the_spot() {
        let run = |later: bool| {
            let mut t = app();
            t.app.ed.seed = 77;
            t.app.project.shapes_mut().extend([square("a", 100.0), square("b", 140.0)]);
            t.app.ed.sel = [0, 1].into();
            if later {
                assert!(t.app.edit_command("boolUnion"));
            } else {
                t.app.edit_run(|s, sel, seed| crate::editcmd::combine(s, sel, seed, "union"));
            }
            let out = (t.app.project.shapes().to_vec(), t.app.ed.sel.clone(), t.app.ed.seed);
            t.app.run_action(&t.ctx.clone(), "undo");
            assert_eq!(t.app.project.shapes().len(), 2);
            out
        };
        let (a, b) = (run(true), run(false));
        assert_eq!(a.0.len(), 1);
        assert_eq!(a, b);
    }

    /// frames that only draw must not look like a change of the drawing, or no long calculation would ever count
    #[test]
    fn drawing_the_window_keeps_the_state() {
        let mut t = app();
        t.app.project.shapes_mut().push(square("a", 100.0));
        t.app.to_machine();
        let at = t.app.work_at();
        for _ in 0..3 {
            let (app, ctx) = (&mut t.app, t.ctx.clone());
            let _ = t.ctx.run_ui(Default::default(), |_| {
                app.model_windows(&ctx);
                app.run_frame(&ctx);
                app.sg_frame(&ctx);
            });
        }
        assert_eq!(t.app.work_at(), at);
    }
}
