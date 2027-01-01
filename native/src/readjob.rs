//! ZEICHNUNGEN EINLESEN, OHNE DASS DAS FENSTER STEHT (SVG, DXF, PDF, EPS, PLT, G-Code): gelesen wird in einem eigenen
//! Faden, mehrere Dateien nacheinander. Kleine Dateien sind fertig, bevor das Bild gezeichnet wird; dauert es länger,
//! steht ein kleines Wartefenster da und alles andere bleibt bedienbar – auch Stopp an einer laufenden Maschine.
use crate::import::{self, Out};
use crate::latest::{patience, SHOW};
use crate::texts::Texts;
use crate::App;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

struct Job {
    name: String,
    started: Instant,
    /// Ergebnis und wie weit die Kennungen gezählt wurden
    rx: Receiver<(Result<Out, String>, u64)>,
}

#[derive(Default)]
pub struct Reads {
    now: Option<Job>,
    next: VecDeque<(String, Vec<u8>)>,
}

impl App {
    /// Datei einlesen und einfügen; kommt dran, wenn die Dateien davor fertig sind
    pub(crate) fn read_open(&mut self, name: String, bytes: Vec<u8>) {
        self.st.models.reads.next.push_back((name, bytes));
        self.read_next();
    }

    fn read_next(&mut self) {
        while self.st.models.reads.now.is_none() {
            let Some((name, bytes)) = self.st.models.reads.next.pop_front() else { return };
            let (send, rx) = channel();
            let (tx, n, bed, mut seed) = (Texts::new(&self.tx.lang), name.clone(), self.project.bed, self.seed);
            let work = move || {
                let r = import::import(&tx, &n, &bytes, bed, &mut seed);
                let _ = send.send((r, seed));
            };
            let _ = std::thread::Builder::new().name("read-file".into()).stack_size(8 << 20).spawn(work);
            self.st.models.reads.now = Some(Job { name, started: Instant::now(), rx });
            self.read_fetch(patience());
            if self.st.models.reads.now.is_some() {
                // inzwischen entstehen hier vielleicht neue Formen: die zählen ihre Kennungen woanders weiter
                self.seed = self.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            }
        }
    }

    /// Fertige Datei übernehmen; `wait` = so lange darauf warten
    fn read_fetch(&mut self, wait: Duration) {
        let Some(job) = &self.st.models.reads.now else { return };
        let (quick, name) = (wait > Duration::ZERO, job.name.clone());
        let got = match job.rx.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => return,
            Ok((r, seed)) => {
                if quick {
                    self.seed = seed;
                }
                r
            }
            // der Faden ist ohne Antwort weg
            Err(RecvTimeoutError::Disconnected) => Err(self.tx.tv("nat.step.broken", &[("e", "thread".into())])),
        };
        self.st.models.reads.now = None;
        match got {
            Ok(out) => {
                if !out.shapes.is_empty() {
                    self.ed.add(&mut self.project, out.shapes);
                    self.refresh(false);
                }
                for l in out.lines {
                    self.log(l);
                }
            }
            Err(e) => self.log(format!("{} {name}: {e}", self.tx.t("imp.error"))),
        }
    }

    /// Ein anderes Projekt geht auf: was noch gelesen wird, gehört nicht hinein
    pub(crate) fn read_stop(&mut self) {
        let r = std::mem::take(&mut self.st.models.reads);
        for name in r.now.into_iter().map(|j| j.name).chain(r.next.into_iter().map(|n| n.0)) {
            self.log(format!("{name}: {}", self.tx.t("nat.step.cancelled")));
        }
    }

    /// Jedes Bild
    pub(crate) fn read_frame(&mut self, ctx: &egui::Context) {
        self.read_fetch(Duration::ZERO);
        self.read_next();
        let r = &self.st.models.reads;
        let Some(job) = &r.now else { return };
        ctx.request_repaint_after(Duration::from_millis(50));
        if job.started.elapsed() < SHOW {
            return;
        }
        let tx = &self.tx;
        let mut stop = false;
        crate::theme::window(tx.t("sp.reading")).id(egui::Id::unique("read-wait")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_TOP, [0.0, 90.0]).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(format!("{} · {} s", crate::simtab::clean_line(&job.name), job.started.elapsed().as_secs()));
            });
            ui.label(tx.t("nat.read.wait"));
            if !r.next.is_empty() {
                ui.label(tx.tv("nat.step.more", &[("n", r.next.len().to_string())]));
            }
            stop = ui.button(tx.t("dlg.cancel")).clicked();
        });
        if stop {
            self.read_stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::slots::tests::app;

    const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="40mm" viewBox="0 0 40 40"><path d="M5 5H35V35H5Z"/></svg>"#;

    #[test]
    fn files_are_added_one_after_the_other_and_each_is_one_step() {
        let mut t = app();
        t.app.read_open("a.svg".into(), SVG.into());
        t.app.read_open("broken.dwg".into(), vec![1, 2, 3]);
        t.app.read_open("b.svg".into(), SVG.into());
        let s = t.app.project.shapes();
        assert_eq!(s.len(), 2);
        assert_ne!(s[0]["id"], s[1]["id"]);
        assert!(t.app.st.log.iter().any(|l| format!("{l:?}").contains("broken.dwg")), "the error is in the log");
        t.app.run_action(&t.ctx.clone(), "undo");
        assert_eq!(t.app.project.shapes().len(), 1);
    }

    /// while a file is being read: another project opens, the drawing must not land in it
    #[test]
    fn another_project_does_not_get_the_drawing() {
        let mut t = app();
        let (send, rx) = channel();
        t.app.st.models.reads.now = Some(Job { name: "a.svg".into(), started: Instant::now(), rx });
        t.app.st.models.reads.next.push_back(("b.svg".into(), SVG.into()));
        t.app.read_fetch(Duration::ZERO);
        assert!(t.app.st.models.reads.now.is_some(), "still reading");
        t.app.read_stop();
        assert!(send.send((Ok(Out { shapes: vec![serde_json::json!({ "id": "x" })], lines: vec![] }), 1)).is_err(), "nobody waits for it any more");
        t.app.read_frame(&t.ctx.clone());
        assert!(t.app.project.shapes().is_empty());
    }
}
