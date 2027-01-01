//! REITER „AUFTRAG“ → „Ausgabe“ wie in der App (rp-cam in core/src/rightpanel.rs): was entsteht (Maschinen-Art, Formen),
//! „G-Code speichern“ und die Hinweise des letzten Laufs. Den G-Code macht gcode.rs mit denselben Rechnungen wie die App;
//! Speichern wie exportGcodeToFile in src/cam.ts (Hinweise in die Konsole, Dialog, Meldung gcw.saved).
//! „Simulation“ zeigt den G-Code auf der Simulations-Seite (schickt nichts). Kosten (costwin.rs), eigene Zeilen
//! (glineswin.rs), G-Code laden und Einrichteblatt (jobwins.rs, sheetwin.rs) öffnen ihre Fenster bzw. Dialoge.
use crate::bgjob::Snap;
use crate::gcode;
use crate::settings::{Settings, Source};
use crate::texts::plain;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{MUTED, WARNING};
use crate::{rpsect, App};
use eframe::egui::{self, vec2, Sense};

/// Was der Reiter vom letzten Lauf zeigt (in egui gemerkt, damit App unverändert bleibt)
#[derive(Clone, Default)]
pub(crate) struct Shown {
    /// Hinweis, woher die Einstellungen kommen
    source: String,
    /// (Warnung?, Text)
    pub(crate) lines: Vec<(bool, String)>,
}

fn source_line(app: &App, s: &Source) -> String {
    match s {
        Source::Read(p) => app.tx.tv("nat.gc.settings", &[("p", p.display().to_string())]),
        Source::Missing(_) => app.tx.t("nat.gc.noSettings"),
        Source::Broken(p, e) => app.tx.tv("nat.gc.badSettings", &[("p", p.display().to_string()), ("e", e.clone())]),
    }
}

impl App {
    pub fn job_tab(&mut self, ui: &mut egui::Ui) {
        let mode = self.project.bed_mode(self.project.active).to_string();
        // Plotter: eigener Bereich (plotwin.rs); mit HPGL (Schneideplotter) fehlt der G-Code-Bereich wie in der App (not-cut)
        if mode == "plotter" {
            self.plot_section(ui);
            if self.plot_cut() {
                return;
            }
        }
        let t = self.tx.t("rp.gcode");
        rpsect::show(ui, "rp.gcode", &t, false, |ui| self.gcode_section(ui, &mode));
        // Aufträge nacheinander (joblistui.rs)
        self.joblist_section(ui);
        // SD-Karte des Boards (sdcard.rs): nur mit einer Maschine im WLAN
        self.card_section(ui);
        // Vor dem Start (not-cut not-lathe) und Werkzeuge im Auftrag (only-mill) – jobout.rs
        if mode != "lathe" {
            self.checklist_section(ui);
        }
        if mode == "mill" {
            self.job_tools_section(ui);
        }
    }

    /// „G-Code“: die Knöpfe untereinander und die Hinweise des letzten Laufs
    fn gcode_section(&mut self, ui: &mut egui::Ui, mode: &str) {
        let id = egui::Id::unique("nat-job-tab");
        let mut shown: Shown = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        // eine lange Rechnung ist inzwischen fertig
        if let Some(s) = self.st.models.works.shown.take() {
            shown = s;
        }
        if shown.source.is_empty() {
            shown.source = source_line(self, &Settings::load().source);
        }
        // wie die App: gleich die Knöpfe (.menu-body, Abstand 6) – ohne eigene Zeile „Art · Formen“

        let w = ui.available_width();
        let row = |ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, text: &str, enabled: bool| {
            let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
            theme::text_button(ui, icons, Btn::Secondary, Slot::At(r), Some(icon), text, enabled)
        };
        let t = self.tx.t("rp.simulate");
        if row(ui, &mut self.icons, "play", &t, true).on_hover_text(self.tx.t("rp.simulateTip")).clicked() {
            shown = self.simulate_gcode();
        }
        if crate::checkwin::checked(mode) {
            let t = self.tx.t("jc.btn");
            if row(ui, &mut self.icons, "check", &t, true).on_hover_text(self.tx.t("jc.btnTip")).clicked() {
                shown.lines = self.check_design(false);
            }
        }
        let t = self.tx.t("cost.button");
        if row(ui, &mut self.icons, "cost", &t, true).on_hover_text(self.tx.t("cost.tip")).clicked() {
            self.cost_open();
        }
        let t = self.tx.t("rp.saveGcode");
        if row(ui, &mut self.icons, "save", &t, true).on_hover_text(self.tx.t("rp.saveGcodeTip")).clicked() {
            shown = self.save_gcode();
        }
        // Datei für Steuerung (nur Fräse, jobout.rs)
        if mode == "mill" {
            rpsect::card(ui, |ui| self.post_rows(ui));
        }
        // den geladenen Job in der Steuerung prüfen (`$C`, chkrun.rs) – nur mit GRBL, es fährt nichts
        if self.link.connected() && self.link.is_grbl() {
            let t = self.tx.t("nat.chk.btn");
            let live = self.runner.job.is_some() && !self.runner.busy() && !self.link.has_job();
            if row(ui, &mut self.icons, "check", &t, live).on_hover_text(crate::texts::plain(&self.tx.t("chk.btnTip"))).clicked() && live {
                self.go_from(crate::startgate::Go::Card(crate::sdcard::To::Check), false);
            }
            // … und ohne Werkzeug abfahren (dryrun.rs)
            if mode != "lathe" {
                let t = self.tx.t("dry.btn");
                if row(ui, &mut self.icons, "dryRun", &t, live).on_hover_text(self.tx.t("dry.btnTip")).clicked() && live {
                    self.go_from(crate::startgate::Go::Card(crate::sdcard::To::Dry), false);
                }
            }
        }
        let t = self.tx.t("glines.btn");
        if row(ui, &mut self.icons, "puzzle", &t, true).on_hover_text(self.tx.t("glines.tip")).clicked() {
            self.glines_open();
        }
        // .rd-Datei: nur mit einer Ruida als gewählter Maschine (only-ruida)
        if self.rd_shown() {
            let t = self.tx.t("rd.save");
            if row(ui, &mut self.icons, "save", &t, true).on_hover_text(self.tx.t("rd.saveTip")).clicked() {
                shown.lines = self.save_rd();
            }
        }
        // „G-Code für Maschine laden“ und daneben 🎬 (den geladenen Job in der Simulation zeigen)
        {
            let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
            let (a, b) = (egui::Rect::from_min_max(r.min, egui::pos2(r.max.x - 39.0, r.max.y)), egui::Rect::from_min_max(egui::pos2(r.max.x - 34.0, r.min.y), r.max));
            let t = self.tx.t("rp.loadGcode");
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::At(a), Some("open"), &t, true).on_hover_text(self.tx.t("rp.loadGcodeTip")).clicked() {
                self.load_gcode_file();
            }
            if theme::text_button(ui, &mut self.icons, Btn::Secondary, Slot::At(b), Some("play"), "", true).on_hover_text(self.tx.t("rp.simJobTip")).clicked() {
                self.sim_loaded_job();
            }
        }
        // Einrichteblatt steht wie in der App unter Maschine → Fahren („Position & Job“, jobtools.rs)

        // Hinweise des letzten Laufs
        if !shown.lines.is_empty() {
            for (warn, l) in &shown.lines {
                ui.label(egui::RichText::new(l).font(theme::font(9.6, W::Regular)).color(if *warn { WARNING } else { MUTED }));
            }
        }
        ui.label(egui::RichText::new(&shown.source).font(theme::font(9.1, W::Regular)).color(MUTED));
        ui.ctx().data_mut(|d| d.insert_temp(id, shown));
    }

    /// Knopf der linken Leiste: „G-Code speichern“ bzw. „Simulation“ wie im Reiter, Hinweise erscheinen dort
    pub(crate) fn job_act(&mut self, ctx: &egui::Context, icon: &str) {
        let shown = match icon {
            "gcodeSave" => self.save_gcode(),
            "simulate" => self.simulate_gcode(),
            _ => return,
        };
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("nat-job-tab"), shown));
    }

    /// „G-Code speichern“ (exportGcodeToFile): Einstellungen der App neu lesen, G-Code machen, Hinweise in die Konsole,
    /// dann der Speichern-Dialog
    /// „Simulation“: G-Code wie beim Speichern machen und auf der Simulations-Seite zeigen. Schickt nichts an die Maschine
    /// und lädt keinen Job (wie rp.simulate in der App).
    pub(crate) fn simulate_gcode(&mut self) -> Shown {
        let snap = self.work_snap();
        self.shown_later("rp.simulate", snap, |snap| snap.job().make(), |app, snap, made, shown| app.simulate_made(&snap.settings, made, shown))
    }

    /// Im Hintergrund rechnen (bgjob.rs), danach im Fenster `then`; es schreibt seine Hinweise in `shown`. Zurück kommt,
    /// was gleich fertig war – sonst holt sich der Reiter die Hinweise, sobald es so weit ist
    pub(crate) fn shown_later<R: Send + 'static>(
        &mut self,
        label: &str,
        snap: Snap,
        calc: impl FnOnce(&Snap) -> R + Send + 'static,
        then: impl FnOnce(&mut App, &Snap, R, &mut Shown) + Send + 'static,
    ) -> Shown {
        let mut shown = Shown { source: source_line(self, &snap.settings.source), lines: vec![] };
        let first = shown.clone();
        self.st.models.works.shown = None;
        self.work(self.tx.t(label), false, move || {
            let r = calc(&snap);
            Box::new(move |app| {
                then(app, &snap, r, &mut shown);
                app.st.models.works.shown = Some(shown);
            })
        });
        self.st.models.works.shown.take().unwrap_or(first)
    }

    fn simulate_made(&mut self, settings: &Settings, made: Result<gcode::Made, gcode::Refusal>, shown: &mut Shown) {
        self.fit_say(made.as_ref(), made.as_ref().is_ok_and(|m| m.gcode.is_some()), false);
        let made = match made {
            Ok(m) => m,
            Err(r) => {
                let msg = self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]);
                shown.lines.push((true, msg.clone()));
                self.log(msg);
                return;
            }
        };
        let Some(text) = made.gcode else {
            let msg = plain(&made.none);
            shown.lines.push((true, msg.clone()));
            self.log(msg);
            return;
        };
        for w in &made.warnings {
            let l = format!("{} {}", self.tx.t("log.warning"), plain(w));
            shown.lines.push((true, l.clone()));
            self.log(l);
        }
        for n in &made.notes {
            self.log(plain(n));
        }
        self.sim_rotary_note(settings);
        let name = self.tx.t("sim.currentDesign");
        self.sim_load_text(&name, text);
        self.st.page = crate::shell::Page::Sim;
    }

    fn save_gcode(&mut self) -> Shown {
        let (snap, name) = (self.work_snap(), gcode::file_name(&self.project, &self.tx));
        self.shown_later("rp.saveGcode", snap, move |snap| snap.job().file(&name), |app, _, out, shown| app.save_made(out, shown))
    }

    fn save_made(&mut self, out: Result<gcode::FileOut, gcode::Refusal>, shown: &mut Shown) {
        let made = out.as_ref().map(|o| &o.made);
        self.fit_say(made, made.is_ok_and(|m| m.gcode.is_some()), true);
        let out = match out {
            Ok(m) => m,
            Err(r) => {
                let msg = self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]);
                shown.lines.push((true, msg.clone()));
                self.log(msg);
                return;
            }
        };
        let made = &out.made;
        if made.gcode.is_none() {
            let msg = plain(&made.none);
            shown.lines.push((true, msg.clone()));
            self.log(msg);
            return;
        }
        for w in &made.warnings {
            let l = format!("{} {}", self.tx.t("log.warning"), plain(w));
            shown.lines.push((true, l.clone()));
            self.log(l);
        }
        for n in &made.notes {
            shown.lines.push((false, plain(n)));
            self.log(plain(n));
        }
        // Post-Prozessor (andere Steuerung, Zoll): Rückprüfung und Hinweise; ohne Text wird nichts gespeichert
        for l in &out.log {
            let warn = l.starts_with(&self.tx.t("log.error")) || l.starts_with(&self.tx.t("log.warning"));
            shown.lines.push((warn, plain(l)));
            self.log(plain(l));
        }
        if let Some(parts) = out.parts {
            self.save_tool_files(parts, shown);
            return;
        }
        let Some(text) = out.text else { return };
        let exts: Vec<&str> = out.exts.iter().map(String::as_str).collect();
        let mut d = crate::filedlg::FileDialog::new().set_title(self.tx.t("rp.saveGcode")).add_filter(self.tx.t("stream.dlgFilter"), &exts).set_file_name(&out.name);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("gcw.saved", &[("p", p.display().to_string())]),
            Err(e) => self.tx.tv("gcw.saveError", &[("e", e.to_string())]),
        };
        shown.lines.push((false, msg.clone()));
        self.log(msg);
    }

    /// Eine Datei je Werkzeug (saveToolFiles in cam.ts): einen Ordner wählen, alle Teile hinein, Namen ins Protokoll.
    /// Gleichnamige Dateien in dem Ordner werden ersetzt (wie in der App, post.note.files sagt es)
    fn save_tool_files(&mut self, parts: Vec<(String, String)>, shown: &mut Shown) {
        if parts.is_empty() {
            return;
        }
        let n = parts.len().to_string();
        let mut d = crate::filedlg::FileDialog::new().set_title(self.tx.tv("post.split.pick", &[("n", n.clone())]));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(dir) = d.pick_folder() else { return };
        // die Namen kommen aus toolsplit.rs und enthalten keine Ordner
        for (file, text) in &parts {
            if let Err(e) = std::fs::write(dir.join(file), text.as_bytes()) {
                let msg = self.tx.tv("gcw.saveError", &[("e", e.to_string())]);
                shown.lines.push((true, msg.clone()));
                self.log(msg);
                return;
            }
        }
        let msg = self.tx.tv("post.split.saved", &[("n", n), ("p", dir.display().to_string())]);
        shown.lines.push((false, msg.clone()));
        self.log(msg);
        for (file, _) in &parts {
            shown.lines.push((false, format!("  {file}")));
            self.log(format!("  {file}"));
        }
    }
}
