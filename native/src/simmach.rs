//! SIMULATION: die rechte Spalte. Unterteil von simtab.rs.
//!
//! Oben fest der Kasten „Job“ mit Stopp (rollt nie weg), dann Warnungen, dann ein Bereich zum Rollen: Verbindung, Manuelle
//! Fahrt, Status & Position und Info – alle zum Zuklappen, gemerkt je Abschnitt (rpsect.rs) –, unten der G-Code.
//! Verbindung, Pfeile und Knöpfe sind dieselben wie im Maschinen-Reiter (machtab.rs), mit denselben Prüfungen. Fahren
//! und Status stehen nur da, solange eine Maschine verbunden ist. Nichts davon fährt von selbst; die Tastatur fährt auf
//! dieser Seite nie (die Pfeiltasten gehören dem Abspieler). Nicht an einer echten Maschine ausprobiert.
use super::*;
use crate::rpsect;

/// so hoch bleibt die G-Code-Liste mindestens
const CODE_MIN: f32 = 170.0;
/// so hoch bleibt der Bereich zum Rollen mindestens
const ROLL_MIN: f32 = 90.0;

/// Kasten wie `sim_box` zum Auf- und Zuklappen; `right` = Wert rechts neben der Überschrift, solange er zu ist
pub(super) fn fold<R>(ui: &mut egui::Ui, key: &str, title: &str, right: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let open = rpsect::is_open(key);
    egui::Frame::new()
        .fill(BG_INPUT)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            let w = ui.available_width();
            ui.set_width(w);
            let (r, resp) = ui.allocate_exact_size(vec2(w, 16.0), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, title));
            let col = if resp.hovered() || resp.has_focus() { theme::ACCENT_HOVER } else { TEXT };
            let p = ui.painter();
            rpsect::arrow(p, pos2(r.min.x + 5.0, r.center().y), 1.0, open, col);
            let t = p.layout_no_wrap(title.to_string(), theme::font(10.8, W::Semi), col);
            let x = r.min.x + 15.0;
            let end = x + t.size().x + 8.0;
            p.galley(pos2(x, r.center().y - t.size().y / 2.0), t, col);
            if !open && !right.is_empty() {
                let mut job = LayoutJob::simple_singleline(right.to_string(), theme::mono(9.4), MUTED);
                job.wrap = egui::text::TextWrapping::truncate_at_width((r.max.x - end).max(0.0));
                let g = p.layout_job(job);
                p.galley(pos2(r.max.x - g.size().x, r.center().y - g.size().y / 2.0), g, MUTED);
            }
            if resp.clicked() {
                rpsect::set_open(key, !open, true);
            }
            open.then(|| {
                ui.add_space(2.0);
                add(ui)
            })
        })
        .inner
}

/// Letzte Zeile der Konsole, die letzten zehn im Hinweis (fremder Text, wird nur gezeigt)
pub(super) fn last_message(ui: &mut egui::Ui, log: &[String]) {
    let Some(last) = log.last() else { return };
    let line = last.lines().next().unwrap_or("");
    let r = ui.add(egui::Label::new(RichText::new(clean_line(line)).font(theme::mono(9.1)).color(DIM)).truncate());
    r.on_hover_text(log[log.len().saturating_sub(10)..].join("\n"));
}

impl App {
    pub(crate) fn sim_side(&mut self, ui: &mut egui::Ui, r: Rect) {
        rpsect::conn_seen(self.link.connected());
        ui.scope_builder(UiBuilder::new().max_rect(r.shrink(8.0)).layout(Layout::top_down(Align::Min)), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            // fest: Stopp rollt nie weg und steht immer an derselben Stelle
            self.sim_job_box(ui);
            self.sim_notes_box(ui);
            self.sim_warn_box(ui);
            let h = (ui.available_height() - CODE_MIN - 8.0).max(ROLL_MIN);
            egui::ScrollArea::vertical().id_salt("sim-side").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                self.sim_machine_boxes(ui);
                self.sim_info_box(ui);
            });
            // auf- oder zugeklappt, verbunden: die Liste ist anders hoch, die aktuelle Zeile wieder ins Bild holen (sim_tick)
            let h = ui.available_height();
            if (h - self.sim.code_h).abs() > 1.0 {
                (self.sim.code_h, self.sim.followed) = (h, None);
                ui.ctx().request_repaint();
            }
            self.sim_code_box(ui);
        });
        // „USB-Gerät suchen“ neben dem Port
        self.usb_window(ui.ctx());
    }

    /// Verbindung, Manuelle Fahrt, Status & Position (die Teile des Maschinen-Reiters)
    fn sim_machine_boxes(&mut self, ui: &mut egui::Ui) {
        let connected = self.link.connected();
        let (t, state) = (self.tx.t("rp.connection"), self.state_text());
        fold(ui, rpsect::SIM_CONN, &t, &state, |ui| {
            rpsect::look(ui);
            self.connect_body(ui);
        });
        if !connected {
            return;
        }
        let pos = self.link.wpos.map_or(String::new(), |p| {
            let v = |i: usize| crate::units::fmt_len(p[i], 1.0, crate::unitfld::inch());
            format!("X {} Y {} Z {}", v(0), v(1), v(2))
        });
        let t = self.tx.t("rp.jog");
        fold(ui, "sim.sec.jog", &t, &pos, |ui| {
            rpsect::look(ui);
            self.dro(ui);
            if self.ex.trace.is_some() {
                ui.add(egui::Label::new(self.tx.t("trc.jogThere")).wrap());
            } else {
                self.jog_body(ui);
            }
        });
        let t = self.tx.t("m.statusSection");
        fold(ui, "sim.sec.status", &t, &state, |ui| {
            rpsect::look(ui);
            self.status_body(ui);
        });
    }
}
