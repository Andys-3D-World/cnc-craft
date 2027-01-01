//! „ZUR MASCHINE“ UND „START“ IN DER JOB-LEISTE – nur das Fenster. Was erlaubt ist, entscheidet run.rs.
//! - „Zur Maschine“ macht den G-Code wie „G-Code speichern“ (gcode.rs, dieselben Meldungen) und legt ihn als Job bereit.
//!   Es schickt nichts an die Maschine.
//! - „Start“ prüft (run.rs), liest dabei `$$` ohne zu warten und zeigt danach die Start-Checkliste. Die Liste ist ein
//!   gewöhnliches Fenster, kein sperrendes: Stopp und Trennen bleiben erreichbar und beenden den Start.
//! Nicht an einer echten Maschine ausprobiert.
use crate::checkwin::Gate;
use crate::gcode;
use crate::run::{self, LoadIn, Pending, Phase, Ready};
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

    /// „Zur Maschine“: G-Code des aktiven Betts machen und als Job laden (build_job in src-ui/jobflow.rs), dann ihn in der
    /// Simulation zeigen wie das alte Programm (Issue #26). Ohne Job bleibt die Seite. Schickt nichts an die Maschine
    pub fn to_machine(&mut self) {
        self.to_machine_then(true);
    }

    /// `show`: danach die Simulation zeigen. Gerechnet wird im Hintergrund (bgjob.rs); bis das Ergebnis da ist, startet nichts
    pub(crate) fn to_machine_then(&mut self, show: bool) {
        // Zweiseitig, Rückseite: erst fragen, ob das Rohteil gewendet ist (ohne Ja kein Job)
        // geteiltes Teil: vorher fragen, ob es das richtige Bett ist (splitask.rs)
        if self.split_ask_first() || self.two_ask_first() {
            return;
        }
        // ein vorbereiteter Start galt dem alten Job: seine Liste darf nicht offen bleiben, während der neue entsteht
        if !self.link.has_job() && self.link.job.is_none() {
            let out = self.runner.cancel(&mut self.link, &self.tx);
            self.log_all(out);
        }
        let (snap, page) = (self.work_snap(), self.st.page);
        let (name, step) = (self.step_label(self.two_design_label()), self.step_now());
        self.work(self.tx.t("rp.toMachine"), true, move || {
            let mut made = snap.job().make();
            let print = crate::jobstale::print_of(&snap.project, &snap.settings);
            let text = made.as_mut().ok().and_then(|m| m.gcode.take());
            // Kennung des Werkzeugs, mit dem der Job anfängt
            let first = made.as_ref().ok().and_then(|m| Some(m.section_tools.first()?.as_ref()?.0 as usize)).and_then(|n| snap.job().tools_now().get(n.checked_sub(1)?)?["id"].as_str().map(String::from));
            let ready = text.map(|text| {
                let (st, mode) = (&snap.settings, snap.project.bed_mode(snap.project.active));
                let spin = if mode == "mill" { spindlestart::stored(st.get(spindlestart::KEY).as_deref()) } else { spindlestart::Setting::default() };
                let s_max = gcode::s_max_now(&snap.project, st, &snap.tx, snap.grbl.as_ref());
                let inp = LoadIn { text: &text, name: &name, mode, print: print.clone(), s_max, spin, rotary: crate::gcodesteps::Rotary::load(st).on, step };
                (Ready::of(inp, &snap.tx), std::sync::Arc::new(text))
            });
            Box::new(move |app| {
                let loaded = app.job_made(&name, made, ready, print, first);
                // wer inzwischen auf einer anderen Seite ist, bleibt dort
                if loaded && show && app.st.page == page {
                    app.st.page = crate::shell::Page::Sim;
                }
            })
        });
    }

    /// Der gerechnete G-Code (`ready`, samt Text) wird der geladene Job. false = nicht geladen
    fn job_made(&mut self, name: &str, made: Result<gcode::Made, gcode::Refusal>, ready: Option<(Ready, std::sync::Arc<String>)>, print: String, first: Option<String>) -> bool {
        // der Text steckt schon in `ready`: ohne ihn gibt es keinen G-Code, und das Fenster sagt, warum
        self.fit_say(made.as_ref(), ready.is_some(), true);
        let made = match made {
            Ok(m) => m,
            Err(r) => {
                let msg = self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]);
                self.log(msg);
                let out = self.runner.unload(&mut self.link, &self.tx);
                self.log_all(out);
                return false;
            }
        };
        let Some((ready, text)) = ready else {
            self.log(plain(&made.none));
            let out = self.runner.unload(&mut self.link, &self.tx);
            self.log_all(out);
            return false;
        };
        for w in &made.warnings {
            let l = format!("{} {}", self.tx.t("log.warning"), plain(w));
            self.log(l);
        }
        for n in &made.notes {
            self.log(plain(n));
        }
        let (out, loaded) = self.runner.put(&mut self.link, ready, &self.tx);
        self.log_all(out);
        let Some(t) = loaded else { return false };
        // fast immer derselbe Text (nur mit Umrichter über M8 nicht): dann genügt er einmal
        let t = std::sync::Arc::new(t);
        let made_text = if t == text { t.clone() } else { text };
        self.built_now(print, made_text, first);
        self.sg.nut = self.runner.job.as_ref().map(|j| (j.id, made.nut.clone()));
        self.check_job(name, t.clone(), true, made.warnings, made.nut);
        self.two_job_loaded();
        self.on_job_loaded(name, t);
        true
    }

    /// Nach jedem Laden (Name, G-Code wie geladen): die Simulation zeigt ihn (wie in der App), ohne die Seite zu wechseln.
    /// Die Simulation schickt nie etwas an die Maschine.
    pub fn on_job_loaded(&mut self, name: &str, text: impl Into<std::sync::Arc<String>>) {
        self.sim_load_text(name, text);
    }

    /// Warum Start gerade grau ist (Text für den Hinweis), None = Start geht
    pub fn start_blocked(&self) -> Option<String> {
        if self.sg.demo.is_some() {
            return Some(self.tx.t("stream.alreadyRunning"));
        }
        if let Some(t) = self.work_start_wait() {
            return Some(t);
        }
        // ohne Maschine: Start zeigt die Vorführung (startgate.rs), sie sendet nichts
        if !self.link.connected() && !self.link.connecting() && self.runner.job.is_some() {
            return None;
        }
        self.runner.start_blocked(&self.link).map(|k| self.tx.t(k)).or_else(|| self.busy_text())
    }

    /// Klick auf „Start“: prüfen, `$$` lesen – weiter geht es in `run_frame`
    pub fn start_click(&mut self) {
        self.go_from(crate::startgate::Go::Start, false);
    }

    /// Jedes Bild: einen vorbereiteten Start weiterbringen und die Checkliste zeigen
    pub fn run_frame(&mut self, ctx: &egui::Context) {
        if !self.runner.busy() {
            return;
        }
        // erst rechnen, wenn es wirklich weitergeht; die Werte der Steuerung sind die von jetzt
        let grbl = self.link.connected().then(|| self.link.settings.clone());
        let now = crate::jobstale::Now { project: &self.project, tx: &self.tx, grbl: grbl.as_ref() };
        let (built, id) = (self.sg.built.as_ref(), self.runner.job.as_ref().map(|j| j.id));
        let out = self.runner.tick(&mut self.link, &|| now.print(built, id), Instant::now(), &self.tx);
        self.log_all(out);
        if let Some(Pending { phase: Phase::Reading { until, .. }, .. }) = &self.runner.pending {
            // die Antwort weckt das Fenster selbst; für die Frist einmal nachsehen
            ctx.request_repaint_after(until.saturating_duration_since(Instant::now()) + Duration::from_millis(20));
        }
        self.checklist(ctx);
        self.lathe_ask(ctx);
        self.limit_ask(ctx);
    }

    /// „Job verlässt die Maschinengrenzen“ (limits_allow in startchkw.rs): „Nicht starten“ ist die Vorgabe
    fn limit_ask(&mut self, ctx: &egui::Context) {
        let tx = &self.tx;
        let Some(Pending { phase: Phase::LimitAsk { list }, .. }) = self.runner.pending.as_ref() else { return };
        let id = egui::Id::unique("nat-limit-ask");
        let shown = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let (mut open, mut force, mut cancel) = (true, false, false);
        crate::theme::window(tx.t("lim.title")).id(id).open(&mut open).collapsible(false).resizable(false).default_width(440.0).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
            for l in list {
                ui.colored_label(crate::theme::DANGER, format!("• {l}"));
            }
            ui.add_space(6.0);
            ui.label(plain(&tx.t("lim.hint")));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let c = ui.add(egui::Button::new(egui::RichText::new(tx.t("lim.cancel")).strong()).fill(crate::theme::ACCENT));
                if !shown {
                    c.request_focus();
                }
                cancel = c.clicked();
                force = ui.button(tx.t("lim.force")).clicked();
            });
        });
        cancel |= !open || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        ctx.data_mut(|d| d.insert_temp(id, !(cancel || force)));
        let out = if cancel {
            self.runner.cancel(&mut self.link, &self.tx)
        } else if force {
            let print = self.print_now();
            self.runner.conn_opts = self.conn_opts_now();
            self.runner.limit_force(&mut self.link, &print, &self.tx)
        } else {
            return;
        };
        self.log_all(out);
    }

    /// Kasten „Erstes Werkzeug“ oben in der Fräs-Checkliste (Issue #31): das Werkzeug aus dem Kopf des Programms, die
    /// erste Drehzahl und – mit eingestellter Oberfräse (Werkzeug-Bibliothek) – die Stufe am Rad. Einmal je Job gerechnet.
    /// Leer = nichts bekannt, dann kein Kasten
    fn first_box(&self, ctx: &egui::Context, job: u64) -> Vec<String> {
        let id = egui::Id::unique(("nat-scl-first", job));
        if let Some(v) = ctx.data(|d| d.get_temp::<Vec<String>>(id)) {
            return v;
        }
        let mut out = vec![];
        if let Some(j) = self.runner.job.as_ref().filter(|j| j.id == job) {
            if !j.first_tool.is_empty() {
                out.push(j.first_tool.clone());
            }
            if let Some(rpm) = run::first_rpm(&j.lines) {
                out.push(self.tx.tv("scl.rpm", &[("rpm", crate::jsmath::js_num(rpm))]));
                let ts = Settings::load().json("cnc_craft_tool_settings").unwrap_or(serde_json::Value::Null);
                let txt = |k: &str| ts.get(k).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
                if let Some(t) = crate::inputs::dial_table(&txt("router"), &txt("dial")) {
                    let d = crate::inputs::dial_for(rpm, &t);
                    let k = match d["out"].as_str() {
                        Some(o) if !o.is_empty() => format!("tl.dialOut.{o}"),
                        _ => "tl.dialPos".into(),
                    };
                    let n = |v: &serde_json::Value| crate::jsmath::js_num(v.as_f64().unwrap_or(0.0));
                    out.push(self.tx.tv(&k, &[("pos", n(&d["pos"])), ("rpm", n(&d["rpm"]))]));
                }
            }
        }
        ctx.data_mut(|d| d.insert_temp(id, out.clone()));
        out
    }

    /// Start-Checkliste (src-ui/startlist.rs): jeder Punkt ein Haken, „Starten“ erst mit allen; Abbrechen, Escape oder
    /// Schließen senden nichts. „Nicht mehr zeigen“ gilt erst mit „Starten“ und landet in der Datei des Probestücks
    /// (`cnc_craft_start_checklist` = "0"; wieder an unter Auftrag → Ausgabe → Vor dem Start, jobout.rs).
    fn checklist(&mut self, ctx: &egui::Context) {
        let first = match self.runner.pending.as_ref() {
            Some(Pending { phase: Phase::Checklist { kind, .. }, job, .. }) if kind.starts_with("mill") => self.first_box(ctx, *job),
            Some(Pending { phase: Phase::Checklist { .. }, .. }) => vec![],
            _ => return,
        };
        let gate = self.check_gate();
        if matches!(gate, Gate::Running(_)) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // fällige Wartung nur zum Lesen: Sie hält den Start nicht auf
        let upkeep = self.upkeep_due();
        let turn = (self.runner.turn != 0.0).then(|| self.runner.turn_text(&self.tx));
        let cold = self.warm_hint();
        let tx = &self.tx;
        let Some(Pending { phase: Phase::Checklist { kind, ticks }, job, .. }) = self.runner.pending.as_mut() else { return };
        let items = run::checklist_items(kind);
        // die Spannmutter steht mit im Ergebnis der Prüfung; bis es da ist, hier
        let known = matches!(gate, Gate::Found { .. } | Gate::Clean);
        let nut = self.sg.nut.as_ref().filter(|n| n.0 == *job && !known).map(|n| n.1.as_slice()).unwrap_or_default();
        let off_id = egui::Id::unique("nat-start-checklist-off");
        let mut off: bool = ctx.data(|d| d.get_temp(off_id)).unwrap_or(false);
        let (mut open, mut go, mut cancel, mut view) = (true, false, false, false);
        let mut care = false;
        let check = self.sg.check.as_mut().filter(|c| c.job == Some(*job));
        let (mut ack, report) = check.as_ref().map_or((false, None), |c| (c.ack, c.report.as_ref()));
        crate::theme::window(tx.t(&format!("scl.title.{kind}")))
            .id(egui::Id::unique("nat-start-checklist"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                if !first.is_empty() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(egui::RichText::new(tx.t("scl.first")).size(11.0).color(crate::theme::MUTED));
                        for (i, l) in first.iter().enumerate() {
                            ui.add(egui::Label::new(egui::RichText::new(l).strong().size(if i == 0 { 16.0 } else { 14.0 })).wrap());
                        }
                    });
                    ui.add_space(6.0);
                }
                ui.label(plain(&tx.t("scl.hint")));
                ui.add_space(6.0);
                for t in turn.iter().chain(&cold) {
                    ui.add(egui::Label::new(egui::RichText::new(t).color(crate::theme::WARNING)).wrap());
                    ui.add_space(4.0);
                }
                for w in nut {
                    ui.add(egui::Label::new(egui::RichText::new(format!("⚠ {w}")).color(crate::theme::DANGER)).wrap());
                    ui.add_space(4.0);
                }
                if gate != Gate::Unknown {
                    view = crate::checkwin::start_row(ui, gate, &mut ack, report, tx);
                    ui.add_space(6.0);
                }
                if !upkeep.is_empty() {
                    care = crate::upkeepwin::start_row(ui, &upkeep, tx);
                    ui.add_space(6.0);
                }
                for (i, item) in items.iter().enumerate() {
                    if let Some(t) = ticks.get_mut(i) {
                        crate::controls::check(ui, t, plain(&tx.t(&run::checklist_key(kind, item))));
                    }
                }
                ui.add_space(4.0);
                if run::checklist_optional(kind) {
                    crate::controls::check(ui, &mut off, egui::RichText::new(plain(&tx.t("scl.off"))).size(11.0).color(crate::theme::MUTED));
                }
                let all = ticks.iter().all(|t| *t) && (ack || !gate.ask());
                (cancel, go) = crate::pagelook::footer(ui, &tx.t("dlg.cancel"), &tx.t("scl.start"), all, |_| {});
            });
        if let Some(c) = check {
            c.ack = ack;
        }
        if view {
            self.check_show();
        }
        if care {
            self.upkeep_open();
        }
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
            let print = self.print_now();
            self.runner.conn_opts = self.conn_opts_now();
            self.runner.confirm(&mut self.link, &print, &self.tx)
        } else {
            return;
        };
        self.log_all(out);
    }
}
