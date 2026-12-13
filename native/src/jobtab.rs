//! REITER „AUFTRAG“ → „Ausgabe“ wie in der App (rp-cam in src-wasm/rightpanel.rs): was entsteht (Maschinen-Art, Formen),
//! „G-Code speichern“ und die Hinweise des letzten Laufs. Den G-Code macht gcode.rs mit denselben Rechnungen wie die App;
//! Speichern wie exportGcodeToFile in src/cam.ts (Hinweise in die Konsole, Dialog, Meldung gcw.saved).
//! „Simulation“ zeigt den G-Code auf der Simulations-Seite (schickt nichts). Kosten (costwin.rs), eigene Zeilen
//! (glineswin.rs), G-Code laden und Einrichteblatt (jobwins.rs, sheetwin.rs) öffnen ihre Fenster bzw. Dialoge.
use crate::gcode::{self, Job};
use crate::gcodeother;
use crate::project::is_back;
use crate::settings::{Settings, Source};
use crate::texts::plain;
use crate::theme::{self, Btn, Slot, W};
use crate::theme::{MUTED, WARNING};
use crate::App;
use eframe::egui::{self, vec2, Sense};

/// Was der Reiter vom letzten Lauf zeigt (in egui gemerkt, damit App unverändert bleibt)
#[derive(Clone, Default)]
struct Shown {
    /// Hinweis, woher die Einstellungen kommen
    source: String,
    /// (Warnung?, Text)
    lines: Vec<(bool, String)>,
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
        let id = egui::Id::unique("nat-job-tab");
        let mode = self.project.bed_mode(self.project.active).to_string();
        theme::section(ui, &self.tx.t("rp.gcode"));
        if mode == "lathe" || mode == "plotter" {
            self.note_box(ui, &self.tx.t("nat.notYet"));
            return;
        }
        let mut shown: Shown = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        if shown.source.is_empty() {
            shown.source = source_line(self, &Settings::load().source);
        }
        // was entsteht: Maschinen-Art und Formen des aktiven Bettes
        let n = self.project.shapes().iter().filter(|s| !is_back(s)).count();
        let what = format!("{} · {}", self.tx.t(&format!("mode.{mode}")), self.tx.tv("reimp.n.shapes", &[("n", n.to_string())]));
        ui.label(egui::RichText::new(what).font(theme::font(10.2, W::Semi)));
        ui.add_space(4.0);

        let w = ui.available_width();
        let row = |ui: &mut egui::Ui, icons: &mut crate::icons::Icons, icon: &str, text: &str, enabled: bool| {
            let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
            theme::text_button(ui, icons, Btn::Secondary, Slot::At(r), Some(icon), text, enabled)
        };
        let t = self.tx.t("rp.simulate");
        if row(ui, &mut self.icons, "play", &t, true).on_hover_text(self.tx.t("rp.simulateTip")).clicked() {
            shown = self.simulate_gcode();
        }
        ui.add_space(4.0);
        let t = self.tx.t("cost.button");
        if row(ui, &mut self.icons, "cost", &t, true).on_hover_text(self.tx.t("cost.tip")).clicked() {
            self.cost_open();
        }
        ui.add_space(4.0);
        let t = self.tx.t("rp.saveGcode");
        if row(ui, &mut self.icons, "save", &t, true).on_hover_text(self.tx.t("rp.saveGcodeTip")).clicked() {
            shown = self.save_gcode();
        }
        ui.add_space(4.0);
        // Plotter: die Datei für den Plotter (HPGL oder G-Code) wie der Knopf im Plotter-Bereich der App – nur speichern
        if mode == "plotter" {
            let gc = gcodeother::plotter_settings(&Settings::load())["format"] == "gcode";
            let t = self.tx.t(if gc { "plt.saveGcode" } else { "plt.save" });
            if row(ui, &mut self.icons, "save", &t, true).clicked() {
                shown = self.save_plotter();
            }
            ui.add_space(4.0);
        }
        for (icon, key, tip) in [("puzzle", "glines.btn", "glines.tip"), ("open", "rp.loadGcode", "rp.loadGcodeTip"), ("clipboard", "sheet.btn", "sheet.tip")] {
            if mode == "lathe" && key == "sheet.btn" {
                continue;
            }
            let t = self.tx.t(key);
            if row(ui, &mut self.icons, icon, &t, true).on_hover_text(self.tx.t(tip)).clicked() {
                match icon {
                    "puzzle" => self.glines_open(),
                    "open" => self.load_gcode_file(),
                    _ => self.sheet_open(),
                }
            }
            ui.add_space(4.0);
        }

        // Hinweise des letzten Laufs
        if !shown.lines.is_empty() {
            ui.add_space(4.0);
            for (warn, l) in &shown.lines {
                ui.label(egui::RichText::new(l).font(theme::font(9.6, W::Regular)).color(if *warn { WARNING } else { MUTED }));
            }
        }
        ui.add_space(6.0);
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
    fn simulate_gcode(&mut self) -> Shown {
        let settings = Settings::load();
        let mut shown = Shown { source: source_line(self, &settings.source), lines: vec![] };
        let made = match (Job { project: &self.project, settings: &settings, tx: &self.tx, grbl: self.link.connected().then_some(&self.link.settings) }.make()) {
            Ok(m) => m,
            Err(r) => {
                let msg = self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]);
                shown.lines.push((true, msg.clone()));
                self.log(msg);
                return shown;
            }
        };
        let Some(text) = made.gcode else {
            let msg = plain(&made.none);
            shown.lines.push((true, msg.clone()));
            self.log(msg);
            return shown;
        };
        for w in &made.warnings {
            let l = format!("{} {}", self.tx.t("log.warning"), plain(w));
            shown.lines.push((true, l.clone()));
            self.log(l);
        }
        let name = self.tx.t("sim.currentDesign");
        self.sim_load_text(&name, text);
        self.st.page = crate::shell::Page::Sim;
        shown
    }

    fn save_gcode(&mut self) -> Shown {
        let settings = Settings::load();
        let mut shown = Shown { source: source_line(self, &settings.source), lines: vec![] };
        let name = gcode::file_name(&self.project, &self.tx);
        let out = Job { project: &self.project, settings: &settings, tx: &self.tx, grbl: self.link.connected().then_some(&self.link.settings) }.file(&name);
        let out = match out {
            Ok(m) => m,
            Err(r) => {
                let msg = self.tx.tv("nat.gc.refuse", &[("what", r.what(&self.tx))]);
                shown.lines.push((true, msg.clone()));
                self.log(msg);
                return shown;
            }
        };
        let made = &out.made;
        if made.gcode.is_none() {
            let msg = plain(&made.none);
            shown.lines.push((true, msg.clone()));
            self.log(msg);
            return shown;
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
            self.save_tool_files(parts, &mut shown);
            return shown;
        }
        let Some(text) = out.text else { return shown };
        let exts: Vec<&str> = out.exts.iter().map(String::as_str).collect();
        let mut d = rfd::FileDialog::new().set_title(self.tx.t("rp.saveGcode")).add_filter(self.tx.t("stream.dlgFilter"), &exts).set_file_name(&out.name);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return shown };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("gcw.saved", &[("p", p.display().to_string())]),
            Err(e) => self.tx.tv("gcw.saveError", &[("e", e.to_string())]),
        };
        shown.lines.push((false, msg.clone()));
        self.log(msg);
        shown
    }

    /// Plotter-Datei speichern (save_file in src-ui/plotph.rs): Rust rechnet, Dialog, schreiben. Schickt nichts an den Plotter
    fn save_plotter(&mut self) -> Shown {
        let settings = Settings::load();
        let mut shown = Shown { source: source_line(self, &settings.source), lines: vec![] };
        let shapes: Vec<serde_json::Value> = self.project.shapes().iter().filter(|s| !is_back(s)).cloned().collect();
        let (job, images) = gcodeother::plotter_job(&shapes, self.project.bed, &settings, &self.tx);
        let out = match gcodeother::plot(&job, images, &self.tx) {
            Ok(o) => o,
            Err(no) => {
                shown.lines.push((true, plain(&no)));
                self.log(plain(&no));
                return shown;
            }
        };
        for w in &out.warnings {
            shown.lines.push((true, format!("⚠ {}", plain(w))));
        }
        let Some(text) = out.text.filter(|t| !t.is_empty()) else {
            let msg = plain(&out.first.unwrap_or_else(|| self.tx.t("gcw.noObjects")));
            self.log(msg);
            return shown;
        };
        let plt = out.ext == "plt";
        let exts: &[&str] = if plt { &["plt", "hpgl"] } else { &["gcode", "nc"] };
        let mut d = rfd::FileDialog::new()
            .set_title(self.tx.t("plt.saveTitle"))
            .add_filter(self.tx.t(if plt { "plt.filterHpgl" } else { "plt.filterGcode" }), exts)
            .set_file_name(format!("cnc-craft.{}", out.ext));
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            d = d.set_directory(dir);
        }
        let Some(p) = d.save_file() else { return shown };
        let msg = match std::fs::write(&p, text.as_bytes()) {
            Ok(()) => self.tx.tv("plt.saved", &[("p", p.display().to_string())]),
            Err(e) => format!("{} {e}", self.tx.t("log.error")),
        };
        shown.lines.push((false, msg.clone()));
        self.log(msg);
        shown
    }

    /// Eine Datei je Werkzeug (saveToolFiles in cam.ts): einen Ordner wählen, alle Teile hinein, Namen ins Protokoll.
    /// Gleichnamige Dateien in dem Ordner werden ersetzt (wie in der App, post.note.files sagt es)
    fn save_tool_files(&mut self, parts: Vec<(String, String)>, shown: &mut Shown) {
        if parts.is_empty() {
            return;
        }
        let n = parts.len().to_string();
        let mut d = rfd::FileDialog::new().set_title(self.tx.tv("post.split.pick", &[("n", n.clone())]));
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
