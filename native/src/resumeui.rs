//! FENSTER „JOB FORTSETZEN“ (src-ui/resh.rs + resw.rs der App) – nur das Fenster; was gesendet wird, baut run.rs
//! (`resumed`, jobresume.rs). Startzeile als Zahl, aus den Sprungmarken oder „kurz vor dem Abbruch“, Vorschau des
//! Vorspanns, dann „Fortsetzen“ und die Rückfrage res.confirm. Erst danach geht es in den gewöhnlichen Start (run.rs:
//! `$$`, Koordinatensystem, Prüfungen, Maschinengrenzen) – ohne Checkliste, wie in der App.
//! Nicht an einer echten Maschine ausprobiert.
use crate::plasmaresume::{Seg, Side, SIDES};
use crate::run;
use crate::texts::{plain, Texts};
use crate::theme;
use crate::App;
use eframe::egui::{self, RichText};

/// Mitten in der Kontur (plasmaresume.rs): Stelle, Seite und Abstand des Einstichs, dazu ein Bild. true = geändert
fn plasma_box(ui: &mut egui::Ui, tx: &Texts, d: &mut run::ResumeDlg) -> bool {
    let Some((at, hole)) = d.spot else { return false };
    let old = d.at;
    let id = ui.scope_id().with("plasma-at");
    ui.add_space(6.0);
    ui.label(RichText::new(tx.t("res.pl.title")).strong());
    egui::Grid::new(id).num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        let mm = |ui: &mut egui::Ui, v: &mut f64, max: f64| ui.add(egui::DragValue::new(v).range(0.0..=max).speed(0.2).max_decimals(1).suffix(" mm"));
        ui.label(tx.t("res.pl.along"));
        mm(ui, &mut d.at.along, 100_000.0);
        ui.end_row();
        ui.label(tx.t("res.pl.side"));
        let name = |s: Side| tx.t(match s {
            Side::Left => "res.pl.left",
            Side::Right => "res.pl.right",
            Side::On => "res.pl.on",
        });
        egui::ComboBox::from_id_salt(id.with("side")).selected_text(name(d.at.side)).width(260.0).show_ui(ui, |ui| {
            for s in SIDES {
                ui.selectable_value(&mut d.at.side, s, name(s));
            }
        });
        ui.end_row();
        if d.at.side != Side::On {
            ui.label(tx.t("res.pl.gap"));
            mm(ui, &mut d.at.gap, 30.0);
            ui.end_row();
        }
    });
    // Ausschnitt rund um die Stelle: gelb = geschnitten, violett = kommt noch, grün = hier geht es weiter, rot = Einstich
    let (r, p) = ui.allocate_painter(egui::vec2(ui.available_width(), 170.0), egui::Sense::hover());
    let p = p.with_clip_rect(r.rect);
    p.rect_filled(r.rect, 6.0, theme::BG_INPUT);
    let k = r.rect.height() / 60.0;
    let to = |q: [f64; 2]| r.rect.center() + egui::vec2((q[0] - at[0]) as f32, (at[1] - q[1]) as f32) * k;
    let near = r.rect.expand(4.0);
    for s in &d.segs {
        let line = |a: [f64; 2], b: [f64; 2], c| {
            let (a, b) = (to(a), to(b));
            if egui::Rect::from_two_pos(a, b).intersects(near) {
                p.line_segment([a, b], egui::Stroke::new(1.6, c));
            }
        };
        // im Stück selbst liegt die Grenze an der Stelle
        let here = on(s, at) && s.line >= d.line && d.segs.iter().find(|q| q.line >= d.line && on(q, at)).is_some_and(|q| q.line == s.line);
        if here {
            line(s.a, at, theme::WARNING);
            line(at, s.b, theme::ACCENT);
        } else {
            let first = d.segs.iter().find(|q| q.line >= d.line && on(q, at)).map_or(d.line, |q| q.line);
            line(s.a, s.b, if s.line < first { theme::WARNING } else { theme::ACCENT });
        }
    }
    p.line_segment([to(hole), to(at)], egui::Stroke::new(1.6, theme::DANGER));
    p.circle_filled(to(hole), 4.5, theme::DANGER);
    p.circle_filled(to(at), 4.0, theme::SUCCESS);
    ui.add(egui::Label::new(RichText::new(tx.t("res.pl.legend")).small().color(theme::MUTED)).wrap());
    d.at != old
}
fn on(s: &Seg, p: [f64; 2]) -> bool {
    let l = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    l(s.a, p) + l(p, s.b) - l(s.a, s.b) < 1e-6
}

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
        let Some(mut job) = self.runner.job.clone() else {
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
            job.at = d.at;
            d.preview = Some((d.line, run::resume_preview(&job, d.line, &wcs, tx)));
            d.spot = run::plasma_plan(&job.lines, &job, d.line, &wcs, tx).ok().flatten().and_then(|p| p.cut);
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
                    let r = ui.add(crate::theme::line(&mut d.buf).desired_width(80.0));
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
                if let Some((l, mm)) = d.stop {
                    let at = [("n", (l + 1).to_string()), ("mm", crate::jsmath::to_fixed(mm, 1))];
                    if ui.button(tx.tv("res.pl.stop", &at)).clicked() {
                        pick = Some(run::resume_clamp(total, l as f64));
                        d.at.along = mm;
                        d.preview = None;
                    }
                }
                if plasma_box(ui, tx, d) {
                    d.preview = None;
                }
                if let Some(n) = d.near.filter(|_| d.stop.is_none()) {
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
                ui.label(RichText::new(plain(&tx.t(if d.spot.is_some() { "res.pl.hint" } else { "res.hint" }))).small());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    go = ui.add_enabled(ok && !d.ask, egui::Button::new(tx.t("res.go"))).clicked();
                    cancel = ui.button(tx.t("dlg.cancel")).clicked();
                });
            });
        if let Some(l) = pick {
            if l != d.line && d.stop.is_none_or(|s| s.0 != l) {
                d.at.along = 0.0;
            }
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
            let q = tx.tv(if d.spot.is_some() { "res.pl.confirm" } else { "res.confirm" }, &[("n", (d.line + 1).to_string())]);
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
            let (from, at) = (d.line, d.at);
            if let Some(j) = self.runner.job.as_mut() {
                j.at = at;
            }
            self.runner.resume = None;
            self.go_from(crate::startgate::Go::Resume(from), false);
        }
    }
}
