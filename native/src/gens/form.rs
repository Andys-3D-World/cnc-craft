//! ZEILEN DER GENERATOR-FENSTER wie im alten Programm (`.gen-left .dlg-row`): Beschriftung links, Feld rechtsbündig am
//! Rand der Spalte, Einheit hinter der Zahl. Das Raster hat zwei gleich breite Spalten (`COL`); Hinweise, große Textfelder
//! und Knopf-Reihen gehen über beide (`note`, `wide`).
use crate::theme;
use eframe::egui::{self, Color32, Vec2};

/// Breite einer Spalte, Abstand dazwischen, beide zusammen
pub const COL: f32 = 190.0;
pub const GAP: f32 = 12.0;
pub const FULL: f32 = COL * 2.0 + GAP;
/// Höhe eines Felds, Breite des Zahlenfelds und der Einheit dahinter
pub const FIELD_H: f32 = 22.0;
pub const NUM_W: f32 = 92.0;
pub const UNIT_W: f32 = 44.0;

/// das Raster selbst
pub fn grid(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui)) {
    ui.spacing_mut().interact_size.y = FIELD_H;
    egui::Grid::new(id).num_columns(2).min_col_width(COL).max_col_width(COL).spacing([GAP, 6.0]).show(ui, add);
}

/// Feld rechtsbündig in der zweiten Spalte (zuerst kommt, was ganz rechts steht)
pub fn right<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(Vec2::new(COL, FIELD_H), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        add(ui)
    })
    .inner
}

/// Platz der Einheit; auch ohne Einheit frei, damit alle Zahlen untereinander stehen
pub fn unit(ui: &mut egui::Ui, text: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(UNIT_W, FIELD_H), egui::Sense::hover());
    ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(11.0), theme::MUTED);
}

/// Text über beide Spalten (`small` = kleine Schrift)
pub fn note(ui: &mut egui::Ui, text: String, color: Color32, small: bool) {
    let size = if small { 11.0 } else { 12.5 };
    let g = ui.painter().layout(text, egui::FontId::proportional(size), color, FULL);
    let (r, _) = ui.allocate_exact_size(Vec2::new(COL, g.size().y), egui::Sense::hover());
    ui.painter().galley(r.min, g, color);
    ui.end_row();
}

/// Inhalt über beide Spalten. Die Höhe vom letzten Bild zählt (beim ersten Mal rechnet das Fenster gleich noch einmal)
pub fn wide<R>(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let key = ui.scope_id().with(("wide", id));
    let h: f32 = ui.data(|d| d.get_temp(key)).unwrap_or(FIELD_H);
    let (r, _) = ui.allocate_exact_size(Vec2::new(COL, h), egui::Sense::hover());
    let area = egui::Rect::from_min_size(r.min, Vec2::new(FULL, h));
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("wide", id)).max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
    let out = add(&mut child);
    let now = child.min_rect().height();
    if (now - h).abs() > 0.5 {
        ui.data_mut(|d| d.insert_temp(key, now));
        ui.ctx().request_discard("generator row height");
    }
    ui.end_row();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beide Spalten bleiben gleich breit, egal was darin steht, und eine Reihe über beide bekommt ihre Höhe
    #[test]
    fn rows_keep_the_column_and_reserve_their_height() {
        let ctx = egui::Context::default();
        let (mut w, mut below, mut tall) = (0.0, 0.0, 0.0);
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(900.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let r = ui.scope(|ui| {
                    grid(ui, "t", |ui| {
                        ui.label("a very long caption that has to wrap because it does not fit into one column");
                        right(ui, |ui| unit(ui, "mm"));
                        ui.end_row();
                        tall = wide(ui, "x", |ui| ui.allocate_exact_size(Vec2::new(FULL, 77.0), egui::Sense::hover()).0.bottom());
                        below = ui.label("next").rect.top();
                        ui.end_row();
                    })
                });
                w = r.response.rect.width();
            });
        }
        assert!((w - FULL).abs() < 1.0, "{w}");
        assert!(below >= tall, "{below} {tall}");
    }
}
