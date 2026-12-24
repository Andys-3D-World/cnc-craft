//! ZEILEN DER GENERATOR-FENSTER wie im alten Programm (`.gen-left .dlg-row`): Beschriftung links, Feld rechtsbündig am
//! Rand der Spalte, Einheit hinter der Zahl. Das Raster hat zwei gleich breite Spalten (`COL`); Hinweise, große Textfelder
//! und Knopf-Reihen gehen über beide (`note`, `wide`).
use crate::theme;
use eframe::egui::{self, Color32, Vec2};

/// Breite einer Spalte, Abstand dazwischen, beide zusammen
pub const COL: f32 = 206.0;
pub const GAP: f32 = 10.0;
pub const FULL: f32 = COL * 2.0 + GAP;
/// Höhe eines Felds, Breite des Zahlenfelds und der Einheit dahinter
pub const FIELD_H: f32 = 22.0;
pub const NUM_W: f32 = 62.0;
pub const UNIT_W: f32 = 37.0;
/// Rand der Karten innen und Abstand zwischen zwei Karten
pub const PAD: f32 = 12.0;
const BETWEEN: f32 = 10.0;
/// Breite der linken Seite ohne Rollbalken
pub const SIDE: f32 = FULL + 2.0 * PAD;

/// das Raster selbst, mit Platz für den Rand der Karten (`card`)
pub fn grid(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui)) {
    ui.spacing_mut().interact_size.y = FIELD_H;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(PAD);
        egui::Grid::new(id).num_columns(2).min_col_width(COL).max_col_width(COL).spacing([GAP, ROW]).show(ui, |ui| {
            OPEN.with(|o| o.set(None));
            add(ui);
            if OPEN.with(|o| o.get().is_some()) {
                close(ui, PAD);
            }
        });
        ui.add_space(PAD);
    });
    ui.add_space(PAD);
}

/// Abstand zweier Zeilen
const ROW: f32 = 7.0;

thread_local! {
    /// angefangene Karte: Platz ihres Hintergrunds in der Zeichen-Liste, linke obere Ecke
    static OPEN: std::cell::Cell<Option<(egui::layers::ShapeIdx, egui::Pos2)>> = const { std::cell::Cell::new(None) };
}
/// Hintergrund der offenen Karte bis zur nächsten Zeile (`more` tiefer)
fn close(ui: &egui::Ui, more: f32) {
    if let Some((idx, top)) = OPEN.with(|o| o.take()) {
        let r = egui::Rect::from_min_max(top, egui::pos2(top.x + SIDE, ui.cursor().top() - ROW + more));
        ui.painter().set(idx, egui::epaint::RectShape::new(r, 10, theme::BG_PANEL2, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside));
    }
}
/// neue Karte mit Überschrift; alle Zeilen bis zur nächsten gehören dazu
pub fn card(ui: &mut egui::Ui, tx: &crate::Texts, key: &str) {
    card_named(ui, tx.t(&format!("gen.sec.{key}")), icon(key));
}
/// Zeichen der Karte (Symbole des Programms, icons.rs)
fn icon(key: &str) -> &'static str {
    match key {
        "text" => "text",
        "font" => "fontTest",
        "shape" => "polygon",
        "size" => "dim",
        "fit" => "thickness",
        "hang" => "keychain",
        "mount" => "screw",
        "deco" => "sparkle",
        "pattern" => "patternFill",
        "content" => "pencil",
        "frame" => "frame",
        "holes" => "hole",
        "pics" => "image",
        "layout" => "layers",
        "roof" => "home",
        "cuts" => "cut",
        "data" => "clipboard",
        "grid" | "grate" => "grid",
        "template" => "shapeLib",
        "symbols" => "heart",
        "insert" | "inlay" => "grid",
        "case" => "screw",
        "openings" => "hole",
        "caddy" => "grid",
        "steps" => "layers",
        "cells" => "grid",
        "lift" => "layers",
        "parts" => "clipboard",
        "slats" => "slatWall",
        "wallback" => "layers",
        "spars" => "wingRibs",
        "light" => "ledSign",
        "lamp" => "lamp",
        "tubeLeft" | "tubeRight" => "tubeCut",
        "sound" | "groove" => "soundArt",
        "wallsplit" => "grid",
        _ => "sliders",
    }
}
thread_local! {
    static ICONS: std::cell::RefCell<crate::icons::Icons> = Default::default();
}
pub fn card_named(ui: &mut egui::Ui, title: String, icon: &str) {
    let first = OPEN.with(|o| o.get().is_none());
    close(ui, PAD);
    let above = if first { 0.0 } else { PAD - ROW + BETWEEN };
    let (r, _) = ui.allocate_exact_size(Vec2::new(COL, above + PAD + 18.0), egui::Sense::hover());
    let top = egui::pos2(r.left() - PAD, r.top() + above);
    let idx = ui.painter().add(egui::Shape::Noop);
    OPEN.with(|o| o.set(Some((idx, top))));
    let mid = top.y + PAD + 8.0;
    // Zeichen auf einem Feld in der Akzentfarbe
    let badge = egui::Rect::from_center_size(egui::pos2(r.left() + 10.0, mid), Vec2::splat(22.0));
    ui.painter().rect_filled(badge, 6, theme::ACCENT.gamma_multiply(0.3));
    ICONS.with(|i| i.borrow_mut().paint(ui.ctx(), ui.painter(), icon, badge.shrink(3.5), theme::ACCENT_HOVER));
    ui.painter().text(egui::pos2(r.left() + 29.0, mid), egui::Align2::LEFT_CENTER, title, theme::font(14.0, theme::W::Semi), theme::TEXT);
    ui.end_row();
}

/// Grenzen des Schiebers: der ganze Bereich, wenn er klein ist, sonst bis etwa zum Dreifachen des Werts. Sie bleiben
/// stehen, solange der Wert hineinpasst (`old`), damit der Schieber beim Ziehen nicht springt
pub fn slide_range(old: Option<[f64; 2]>, v: f64, min: f64, max: f64, step: f64) -> [f64; 2] {
    let v = if v.is_finite() { v.clamp(min, max) } else { min };
    if max - min <= step * 120.0 {
        return [min, max];
    }
    if let Some(r) = old.filter(|r| v >= r[0] && v <= r[1] && r[0] >= min && r[1] <= max) {
        return r;
    }
    let raw = (v.abs() * 2.5).max(step * 40.0).max(min.max(0.0) + step * 40.0);
    let ten = 10f64.powf(raw.log10().floor());
    let hi = [1.0, 2.0, 3.0, 5.0, 10.0].into_iter().map(|k| k * ten).find(|x| *x >= raw).unwrap_or(raw);
    [if min < 0.0 { min.max(-hi) } else { min }, hi.min(max)]
}
/// gezogener Wert: auf ein Vielfaches des Schritts
pub fn snap(v: f64, step: f64, min: f64, max: f64) -> f64 {
    let s = if step > 0.0 { (v / step).round() * step } else { v };
    ((s * 1e4).round() / 1e4).clamp(min, max)
}
/// Schieber; `true`, wenn er gezogen wurde
pub fn slider(ui: &mut egui::Ui, id: egui::Id, v: &mut f64, min: f64, max: f64, step: f64, width: f32) -> bool {
    let key = id.with("slide-range");
    let old: Option<[f64; 2]> = ui.data(|d| d.get_temp(key));
    let [lo, hi] = slide_range(old, *v, min, max, step);
    ui.data_mut(|d| d.insert_temp(key, [lo, hi]));
    let mut x = v.clamp(lo, hi);
    let r = ui.scope(|ui| {
        ui.spacing_mut().slider_width = width;
        ui.spacing_mut().slider_rail_height = 4.0;
        ui.spacing_mut().interact_size.y = 16.0;
        let vis = ui.visuals_mut();
        vis.slider_trailing_fill = true;
        vis.handle_shape = egui::style::HandleShape::Circle;
        vis.selection.bg_fill = theme::ACCENT;
        vis.widgets.inactive.bg_fill = theme::BORDER;
        ui.add(egui::Slider::new(&mut x, lo..=hi).show_value(false))
    });
    if r.inner.changed() {
        let n = snap(x, step, lo, hi);
        if n != *v {
            *v = n;
            return true;
        }
    }
    false
}

/// Schalter statt eines Hakens
pub fn toggle(ui: &mut egui::Ui, on: bool, v: &mut bool) -> bool {
    let sense = if on { egui::Sense::click() } else { egui::Sense::hover() };
    let (r, mut resp) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), sense);
    if resp.clicked() {
        *v = !*v;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, on, *v, ""));
    let t = ui.ctx().animate_bool_with_time(resp.id, *v, 0.12);
    let k = if on { 1.0 } else { 0.45 };
    let back = if *v { theme::ACCENT } else { theme::BORDER };
    let edge = if resp.hovered() || resp.has_focus() { theme::ACCENT_HOVER } else { back };
    ui.painter().rect(r, 10, back.gamma_multiply(k), egui::Stroke::new(1.0, edge.gamma_multiply(k)), egui::StrokeKind::Inside);
    ui.painter().circle_filled(egui::pos2(egui::lerp(r.left() + 10.0..=r.right() - 10.0, t), r.center().y), 7.0, Color32::WHITE.gamma_multiply(k));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).changed()
}

/// Auswahl: bis zu vier kurze Werte stehen nebeneinander, sonst eine Liste. `opts` = (Wert, Text)
pub fn choice(ui: &mut egui::Ui, id: &str, v: &mut String, opts: &[(String, String)]) {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let gal: Vec<_> = opts.iter().map(|o| ui.painter().layout_no_wrap(o.1.clone(), font.clone(), Color32::PLACEHOLDER)).collect();
    let need: f32 = gal.iter().map(|g| g.size().x + 14.0).sum::<f32>() + 4.0;
    if opts.len() < 2 || opts.len() > 4 || need > COL || !opts.iter().any(|o| o.0 == *v) {
        let shown = opts.iter().find(|o| o.0 == *v).map(|o| o.1.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt(id).selected_text(shown).width(COL).truncate().show_ui(ui, |ui| {
            for (k, l) in opts {
                ui.selectable_value(v, k.clone(), l);
            }
        });
        return;
    }
    let (all, _) = ui.allocate_exact_size(Vec2::new(COL, FIELD_H + 2.0), egui::Sense::hover());
    ui.painter().rect(all, 7, theme::BG_INPUT, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let more = (COL - need) / opts.len() as f32;
    let mut x = all.left() + 2.0;
    for (k, (o, g)) in opts.iter().zip(gal).enumerate() {
        let w = g.size().x + 14.0 + more;
        let r = egui::Rect::from_min_size(egui::pos2(x, all.top() + 2.0), Vec2::new(w, FIELD_H - 2.0));
        x += w;
        let resp = ui.interact(r, ui.scope_id().with((id, k)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, o.0 == *v, &o.1));
        let mine = o.0 == *v;
        if mine || resp.hovered() || resp.has_focus() {
            ui.painter().rect_filled(r, 5, if mine { theme::ACCENT } else { theme::BORDER });
        }
        ui.painter().galley(r.center() - g.size() / 2.0, g, if mine { Color32::WHITE } else { theme::TEXT });
        if resp.clicked() {
            *v = o.0.clone();
        }
    }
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
        assert!((w - SIDE).abs() < 1.0, "{w}");
        assert!(below >= tall, "{below} {tall}");
    }

    /// der Schieber reicht über den Wert hinaus, springt beim Ziehen nicht und bleibt in den Grenzen
    #[test]
    fn slider_ranges_fit_the_value() {
        assert_eq!(slide_range(None, 4.0, 0.0, 12.0, 1.0), [0.0, 12.0]);
        assert_eq!(slide_range(None, 25.0, 3.0, 1000.0, 1.0), [3.0, 100.0]);
        assert_eq!(slide_range(Some([3.0, 100.0]), 98.0, 3.0, 1000.0, 1.0), [3.0, 100.0]);
        assert_eq!(slide_range(Some([3.0, 100.0]), 400.0, 3.0, 1000.0, 1.0), [3.0, 1000.0]);
        assert_eq!(slide_range(None, 0.0, 0.0, 2000.0, 1.0), [0.0, 50.0]);
        let [lo, hi] = slide_range(None, 0.0, -20.0, 100.0, 0.1);
        assert!(lo < 0.0 && lo >= -20.0 && hi >= 4.0);
        for (v, min, max, step) in [(5000.0, 1.0, 100000.0, 10.0), (0.1, 0.01, 10.0, 0.01), (50.0, 0.1, f64::MAX, 1.0)] {
            let [lo, hi] = slide_range(None, v, min, max, step);
            assert!(lo <= v && v <= hi && lo >= min && hi <= max, "{v} {lo} {hi}");
        }
        assert_eq!((snap(10.4, 1.0, 3.0, 100.0), snap(0.123, 0.05, 0.0, 5.0), snap(2.9, 1.0, 3.5, 9.0)), (10.0, 0.1, 3.5));
    }
}
