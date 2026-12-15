//! STEP EINLESEN, OHNE DASS DAS FENSTER STEHT: gerechnet wird im Hintergrund (stepocct.rs, eigener Thread), hier sind die
//! Warteschlange, das kleine Wartefenster mit „Abbrechen“ und was mit dem fertigen Modell geschieht – Import-Fenster,
//! „Zeichnung neu einlesen“ oder zweites Modell im Reparatur-Fenster. Mehrere Dateien kommen nacheinander dran.
use crate::modelcore::{self as mc, Model};
use crate::stepocct::Fail;
use crate::texts::Texts;
use crate::App;
use eframe::egui;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Was mit dem Modell geschehen soll
pub enum Goal {
    /// Fenster „3D-Modell in 2D umwandeln“
    Import,
    /// Neu einlesen: Zeichnung im Projekt, Schnitt-Einstellungen vom letzten Mal
    Reimport(String, Option<Value>),
    /// zweites Modell im Fenster „Reparieren und bearbeiten“
    Second,
}

type Read = Result<(Model, Vec<String>), String>;

struct Job {
    name: String,
    bytes: Arc<Vec<u8>>,
    goal: Goal,
    cancel: Arc<AtomicBool>,
    started: Instant,
    rx: Receiver<Read>,
}

#[derive(Default)]
pub struct Steps {
    now: Option<Job>,
    next: VecDeque<(String, Vec<u8>, Goal)>,
}

pub fn is_step(name: &str) -> bool {
    matches!(crate::import::ext_of(name).as_str(), "step" | "stp")
}

/// Fehler → Text wie in der App (parseStep in meshImport.ts)
pub fn fail_text(tx: &Texts, f: &Fail) -> String {
    match f {
        Fail::Read => tx.t("m3d.errStep"),
        Fail::Empty => tx.t("m3d.errStepEmpty"),
        Fail::Library(e) => format!("{} ({e})", tx.t("m3d.errOcct")),
        Fail::Cancelled => tx.t("nat.step.cancelled"),
        Fail::Time => tx.tv("nat.step.time", &[("n", (crate::stepocct::MAX_TIME.as_secs() / 60).to_string())]),
        Fail::Broken(e) => tx.tv("nat.step.broken", &[("e", e.clone())]),
    }
}

fn start(lang: &str, name: String, bytes: Vec<u8>, goal: Goal) -> Job {
    let (tx, rx) = channel();
    let (bytes, cancel) = (Arc::new(bytes), Arc::new(AtomicBool::new(false)));
    let (l, n, b, c) = (lang.to_string(), name.clone(), bytes.clone(), cancel.clone());
    let work = move || {
        // auch das Zusammenfügen der Ecken (groß bei vielen Dreiecken) läuft hier
        let _ = tx.send(mc::read_step(&Texts::new(&l), &n, &b, &c));
    };
    // klappt der Thread nicht, ist rx gleich zu Ende und `step_frame` meldet es
    let _ = std::thread::Builder::new().name("step-read".into()).spawn(work);
    Job { name, bytes, goal, cancel, started: Instant::now(), rx }
}

impl App {
    /// STEP-Datei in die Warteschlange; die Zeile „Lese …“ hat der Aufrufer schon geschrieben
    pub(crate) fn step_open(&mut self, name: String, bytes: Vec<u8>, goal: Goal) {
        self.st.models.step.next.push_back((name, bytes, goal));
        self.step_next();
    }

    fn step_next(&mut self) {
        if self.st.models.step.now.is_some() {
            return;
        }
        let Some((name, bytes, goal)) = self.st.models.step.next.pop_front() else { return };
        self.log(self.tx.t("m3d.stepWait"));
        self.st.models.step.now = Some(start(&self.tx.lang, name, bytes, goal));
    }

    /// einmal je Bild: fertig? Sonst Wartefenster zeigen
    pub(crate) fn step_frame(&mut self, ctx: &egui::Context) {
        let Some(job) = self.st.models.step.now.take() else { return };
        match job.rx.try_recv() {
            Ok(r) => self.step_done(job, r),
            Err(TryRecvError::Disconnected) => {
                let e = fail_text(&self.tx, &Fail::Broken("thread".into()));
                self.step_done(job, Err(e));
            }
            Err(TryRecvError::Empty) => {
                let tx = &self.tx;
                let more = self.st.models.step.next.len();
                let mut stop = false;
                crate::theme::window("STEP").id(egui::Id::unique("step-wait")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 80.0]).show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{} · {} s", crate::simtab::clean_line(&job.name), job.started.elapsed().as_secs()));
                    });
                    ui.label(tx.t("nat.step.wait"));
                    if more > 0 {
                        ui.label(tx.tv("nat.step.more", &[("n", more.to_string())]));
                    }
                    stop = ui.button(tx.t("dlg.cancel")).clicked();
                });
                if stop {
                    // der Rechen-Thread hört beim nächsten Takt auf; gewartet wird darauf nicht
                    job.cancel.store(true, Ordering::Relaxed);
                    let e = fail_text(&self.tx, &Fail::Cancelled);
                    self.step_done(job, Err(e));
                    return;
                }
                self.st.models.step.now = Some(job);
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    fn step_done(&mut self, job: Job, r: Read) {
        match r {
            Ok((m, lines)) => {
                self.log(self.tx.tv("m3d.stepDone", &[("s", crate::jsmath::to_fixed(job.started.elapsed().as_secs_f64(), 1))]));
                for l in lines {
                    self.log(l);
                }
                match job.goal {
                    Goal::Import => self.st.models.stl = Some(crate::stlwin::StlWin::new(m)),
                    Goal::Reimport(source, last) => {
                        let bytes = Arc::try_unwrap(job.bytes).unwrap_or_else(|b| b.to_vec());
                        self.st.models.stl = Some(crate::stlwin::StlWin::reimport(m, source, bytes, last.as_ref()));
                    }
                    Goal::Second => {
                        // das Fenster kann inzwischen zu sein
                        if let Some(w) = &mut self.st.models.mesh {
                            w.take_second(job.name, crate::meshedit::second_of(&self.tx, &m));
                        }
                    }
                }
            }
            Err(e) => self.log(self.tx.tv("stl.loadError", &[("e", e)])),
        }
        self.step_next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Auftrag wie im Programm: Ergebnis kommt aus dem Hintergrund, mit den Zeilen der App
    #[test]
    fn job_runs_in_the_background() {
        let all: Vec<Value> = serde_json::from_str(include_str!("../tests/fixtures/step-twins.json")).unwrap();
        let text = all[0]["text"].as_str().unwrap().as_bytes().to_vec();
        let j = start("en", "platte.STP".into(), text, Goal::Import);
        let (m, lines) = j.rx.recv_timeout(Duration::from_secs(300)).unwrap().unwrap();
        assert_eq!(m.size, ["40.0", "25.0", "6.0"]);
        assert_eq!(lines, ["[3D] 520 triangles (STEP), size X 40.0 × Y 25.0 × Z 6.0 mm"]);
        assert!(is_step("A.Stp") && is_step("b.step") && !is_step("step.stl"));
    }

    #[test]
    fn errors_are_texts_of_the_app() {
        let tx = Texts::new("en");
        let j = start("en", "x.step".into(), b"hello".to_vec(), Goal::Import);
        assert_eq!(j.rx.recv_timeout(Duration::from_secs(300)).unwrap().err(), Some(tx.t("m3d.errStep")));
        assert!(fail_text(&tx, &Fail::Time).contains("10"));
        assert!(fail_text(&tx, &Fail::Broken("abort".into())).contains("abort"));
    }
}
