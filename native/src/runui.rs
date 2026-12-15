//! „ZUR MASCHINE“ UND „START“ IN DER JOB-LEISTE – nur das Fenster. Was erlaubt ist, entscheidet run.rs.
//! - „Zur Maschine“ macht den G-Code wie „G-Code speichern“ (gcode.rs, dieselben Meldungen) und legt ihn als Job bereit.
//!   Es schickt nichts an die Maschine.
//! - „Start“ prüft (run.rs), liest dabei `$$` ohne zu warten und zeigt danach die Start-Checkliste. Die Liste ist ein
//!   gewöhnliches Fenster, kein sperrendes: Stopp und Trennen bleiben erreichbar und beenden den Start.
//! Nicht an einer echten Maschine ausprobiert.
use crate::gcode::{self, Job};
use crate::run::{self, LoadIn, Pending, Phase};
use crate::settings::Settings;
use crate::spindlestart;
use crate::texts::plain;
use crate::App;
use eframe::egui;
use std::time::{Duration, Instant};

impl App {
    fn log_all(&mut self, lines: Vec<String>) {
        for l in lines {
            self.log(l);
        }
    }

    /// „Zur Maschine“: G-Code des aktiven Betts machen und als Job laden (build_job in src-ui/jobflow.rs)
    pub fn to_machine(&mut self) {
        // Zweiseitig, Rückseite: erst fragen, ob das Rohteil gewendet ist (ohne Ja kein Job)
        if self.two_ask_first() {
            return;
        }
        let st = Settings::load();
        let made = Job { project: &self.project, settings: &st, tx: &self.tx, grbl: self.link.connected().then_some(&self.link.settings) }.make();
        let made = match made {
            Ok(m) => m,
            Err(r) => {
                let msg = self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]);
                self.log(msg);
                let out = self.runner.unload(&mut self.link, &self.tx);
                self.log_all(out);
                return;
            }
        };
        let Some(text) = made.gcode else {
            self.log(plain(&made.none));
            let out = self.runner.unload(&mut self.link, &self.tx);
            self.log_all(out);
            return;
        };
        for w in &made.warnings {
            let l = format!("{} {}", self.tx.t("log.warning"), plain(w));
            self.log(l);
        }
        for n in &made.notes {
            self.log(plain(n));
        }
        let mode = self.project.bed_mode(self.project.active).to_string();
        let spin = if mode == "mill" { spindlestart::stored(st.get(spindlestart::KEY).as_deref()) } else { spindlestart::Setting::default() };
        let name = self.two_design_label();
        let inp = LoadIn { text: &text, name: &name, mode: &mode, print: run::fingerprint(&self.project), s_max: gcode::laser_s_max(&st, &self.tx), spin, rotary: crate::gcodesteps::Rotary::load(&st).on };
        let (out, loaded) = self.runner.load(&mut self.link, inp, &self.tx);
        self.log_all(out);
        if let Some(t) = loaded {
            self.two_job_loaded();
            self.on_job_loaded(&name, &t);
        }
    }

    /// Nach jedem Laden (Name, G-Code wie geladen): die Simulation zeigt ihn (wie in der App), ohne die Seite zu wechseln.
    /// Die Simulation schickt nie etwas an die Maschine.
    pub fn on_job_loaded(&mut self, name: &str, text: &str) {
        self.sim_load_text(name, text.to_string());
    }

    /// Warum Start gerade grau ist (Text für den Hinweis), None = Start geht
    pub fn start_blocked(&self) -> Option<String> {
        self.runner.start_blocked(&self.link).map(|k| self.tx.t(k))
    }

    /// Klick auf „Start“: prüfen, `$$` lesen – weiter geht es in `run_frame`
    pub fn start_click(&mut self) {
        // ein Makro fährt gerade (jobrun.rs der App)
        if self.b3.mac.running() {
            self.log(self.tx.t("macro.block.busy"));
            return;
        }
        let print = run::fingerprint(&self.project);
        let checklist = Settings::load().get(run::CHECKLIST_KEY);
        self.runner.rack_on = self.rack_on_now();
        self.runner.conn_opts = self.conn_opts_now();
        let out = self.runner.click(&mut self.link, &print, checklist, Instant::now(), &self.tx);
        self.log_all(out);
    }

    /// Jedes Bild: einen vorbereiteten Start weiterbringen und die Checkliste zeigen
    pub fn run_frame(&mut self, ctx: &egui::Context) {
        if !self.runner.busy() {
            return;
        }
        let project = &self.project;
        let out = self.runner.tick(&mut self.link, &|| run::fingerprint(project), Instant::now(), &self.tx);
        self.log_all(out);
        if let Some(Pending { phase: Phase::Reading { until, .. }, .. }) = &self.runner.pending {
            // die Antwort weckt das Fenster selbst; für die Frist einmal nachsehen
            ctx.request_repaint_after(until.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
        self.checklist(ctx);
        self.lathe_ask(ctx);
    }

    /// Start-Checkliste (src-ui/startlist.rs): jeder Punkt ein Haken, „Starten“ erst mit allen; Abbrechen, Escape oder
    /// Schließen senden nichts. „Nicht mehr zeigen“ gilt erst mit „Starten“ und landet in der Datei des Probestücks
    /// (`cnc_craft_start_checklist` = "0"; wieder an unter Auftrag → Ausgabe → Vor dem Start, jobout.rs).
    fn checklist(&mut self, ctx: &egui::Context) {
        let tx = &self.tx;
        let Some(Pending { phase: Phase::Checklist { kind, ticks }, .. }) = self.runner.pending.as_mut() else { return };
        let items = run::checklist_items(kind);
        let off_id = egui::Id::unique("nat-start-checklist-off");
        let mut off: bool = ctx.data(|d| d.get_temp(off_id)).unwrap_or(false);
        let (mut open, mut go, mut cancel) = (true, false, false);
        egui::Window::new(tx.t(&format!("scl.title.{kind}")))
            .id(egui::Id::unique("nat-start-checklist"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(plain(&tx.t("scl.hint")));
                ui.add_space(6.0);
                for (i, item) in items.iter().enumerate() {
                    if let Some(t) = ticks.get_mut(i) {
                        ui.checkbox(t, plain(&tx.t(&format!("scl.{kind}.{item}"))));
                    }
                }
                ui.add_space(4.0);
                ui.checkbox(&mut off, egui::RichText::new(plain(&tx.t("scl.off"))).size(11.0).color(crate::theme::MUTED));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let all = ticks.iter().all(|t| *t);
                    go = ui.add_enabled(all, egui::Button::new(tx.t("scl.start"))).clicked();
                    cancel = ui.button(tx.t("dlg.cancel")).clicked();
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if cancel || !open || go {
            ctx.data_mut(|d| d.remove::<bool>(off_id));
        } else {
            ctx.data_mut(|d| d.insert_temp(off_id, off));
        }
        let out = if cancel || !open {
            self.runner.cancel(&mut self.link, &self.tx)
        } else if go {
            if off {
                self.checklist_store(false);
            }
            let print = run::fingerprint(&self.project);
            self.runner.conn_opts = self.conn_opts_now();
            self.runner.confirm(&mut self.link, &print, &self.tx)
        } else {
            return;
        };
        self.log_all(out);
    }
}
