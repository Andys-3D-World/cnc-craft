//! FENSTER „JOB FORTSETZEN“ (src-ui/resh.rs + resw.rs der App) – nur das Fenster; was gesendet wird, baut run.rs
//! (`resumed`, jobresume.rs). Startzeile als Zahl, aus den Sprungmarken oder „kurz vor dem Abbruch“, Vorschau des
//! Vorspanns, dann „Fortsetzen“ und die Rückfrage res.confirm. Erst danach geht es in den gewöhnlichen Start (run.rs:
//! `$$`, Koordinatensystem, Prüfungen, Maschinengrenzen) – ohne Checkliste, wie in der App.
//! Nicht an einer echten Maschine ausprobiert.
use crate::run;
use crate::texts::plain;
use crate::theme;
use crate::App;
use eframe::egui::{self, RichText};

impl App {
    /// Knopf „Fortsetzen ab …“ in der Job-Leiste
    pub fn resume_click(&mut self) {
        match self.runner.resume_open(&self.link, &self.tx) {
            Ok(d) => self.runner.resume = Some(d),
            Err(e) => self.log(e),
        }
    }

    /// Jedes Bild: das Fenster, solange es offen ist. Läuft inzwischen ein Job, geht es zu
    pub fn resume_frame(&mut self, ctx: &egui::Context) {
        if self.runner.resume.is_none() {
            return;
        }
        let Some(job) = self.runner.job.clone() else {
            self.runner.resume = None;
            return;
        };
        if self.link.has_job() || self.link.job.is_some() {
            self.runner.resume = None;
            return;
        }
        let tx = &self.tx;
        let wcs = self.link.watch.wcs().0;
        let total = job.lines.len();
        let Some(d) = self.runner.resume.as_mut() else { return };
        if d.preview.as_ref().map(|p| p.0) != Some(d.line) {
            d.preview = Some((d.line, run::resume_preview(&job, d.line, &wcs, tx)));
        }
        let mut head = tx.tv("res.job", &[("name", job.name.clone()), ("n", total.to_string())]);
        if let Some(a) = d.abort {
            head += &format!(" {}", tx.tv("res.abortedAt", &[("n", a.to_string())]));
        }
        let (mut open, mut go, mut cancel) = (true, false, false);
        let mut pick: Option<usize> = None;
        crate::theme::window(tx.t("res.title"))
            .id(egui::Id::unique("nat-resume"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(plain(&head));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(tx.t("res.line"));
                    let r = ui.add(egui::TextEdit::singleline(&mut d.buf).desired_width(80.0));
                    if r.lost_focus() {
                        pick = Some(run::resume_line_of(total, &d.buf));
                    }
                    ui.label(format!("/ {total}"));
                });
                let marks: Vec<&(usize, String)> = job.marks.iter().filter(|m| m.0 > 0).collect();
                if !marks.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(tx.t("res.markTool"));
                        let cur = marks.iter().find(|m| m.0 == d.line).map(|m| m.1.clone()).unwrap_or_else(|| "—".into());
                        egui::ComboBox::from_id_salt("nat-resume-mark").selected_text(cur).width(260.0).show_ui(ui, |ui| {
                            for (l, label) in &marks {
                                let t = format!("{} · {}", tx.tv("res.lineShort", &[("n", (l + 1).to_string())]), label);
                                if ui.selectable_label(d.line == *l, t).clicked() {
                                    pick = Some(run::resume_clamp(total, *l as f64));
                                }
                            }
                        });
                    });
                }
                if let Some(n) = d.near {
                    if ui.button(tx.tv(if d.at_change { "res.nearChange" } else { "res.near" }, &[("n", (n + 1).to_string())])).clicked() {
                        pick = Some(run::resume_clamp(total, n as f64));
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tx.t("res.preTitle")).strong());
                let ok = match d.preview.as_ref().map(|p| &p.1) {
                    Some(Ok((pre, warn))) => {
                        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                            ui.label(RichText::new(pre.as_str()).font(theme::mono(10.5)));
                        });
                        if !warn.is_empty() {
                            ui.label(RichText::new(warn.join("\n")).color(theme::WARNING));
                        }
                        true
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(e.as_str()).color(theme::WARNING));
                        false
                    }
                    None => false,
                };
                ui.add_space(4.0);
                ui.label(RichText::new(plain(&tx.t("res.hint"))).small());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    go = ui.add_enabled(ok && !d.ask, egui::Button::new(tx.t("res.go"))).clicked();
                    cancel = ui.button(tx.t("dlg.cancel")).clicked();
                });
            });
        if let Some(l) = pick {
            d.line = l;
            d.buf = (l + 1).to_string();
            d.ask = false;
        }
        if go {
            d.ask = true;
        }
        // Rückfrage: erst „Ja“ startet (über den gewöhnlichen Start-Ablauf)
        let mut yes = false;
        if d.ask {
            let q = tx.tv("res.confirm", &[("n", (d.line + 1).to_string())]);
            crate::theme::window(tx.t("res.title"))
                .id(egui::Id::unique("nat-resume-ask"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(plain(&q));
                    // dieselben Warnungen noch einmal (falsches Werkzeug), damit sie vor dem „Ja“ niemand übersieht
                    if let Some((_, Ok((_, warn)))) = d.preview.as_ref().filter(|(_, p)| p.as_ref().is_ok_and(|p| !p.1.is_empty())) {
                        ui.label(RichText::new(warn.join("\n")).color(theme::WARNING));
                    }
                    ui.horizontal(|ui| {
                        if ui.button(tx.t("dlg.cancel")).clicked() {
                            d.ask = false;
                        }
                        yes = ui.button(tx.t("res.go")).clicked();
                    });
                });
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if cancel || !open {
            self.runner.resume = None;
            return;
        }
        if yes {
            let from = d.line;
            self.runner.resume = None;
            self.go_from(crate::startgate::Go::Resume(from), false);
        }
    }
}
