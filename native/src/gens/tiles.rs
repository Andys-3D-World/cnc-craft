//! KACHELN DER SYMBOLE: alle Symbole der Generatoren (Formen-Bibliothek, Namen-Symbole, `symbols.rs`) nach Gruppen, mit
//! Reitern darüber. Dieselbe Auswahl steht im Namen-Generator und auf der Karte „Symbole“ jedes anderen Generators.
use super::{name_gen, symbols, XY};
use crate::polyclip::Multi;
use crate::texts::Texts;
use crate::theme::{ACCENT, BG_INPUT, BG_PANEL2, BORDER, MUTED, TEXT};
use eframe::egui::{self, Color32, Rect, Vec2};
use std::sync::OnceLock;

/// fertige Kachel: Kennung, Text-Schlüssel, Umrisse und Füllung (100er-Feld, Y nach oben)
pub struct Tile {
    pub id: String,
    pub key: String,
    rings: Multi,
    tris: Vec<[XY; 3]>,
}
impl Tile {
    fn new(id: &str, key: String) -> Self {
        let rings = area(id);
        let tris = super::look::even_odd(&rings.iter().flatten().map(Vec::as_slice).collect::<Vec<_>>());
        Tile { id: id.to_string(), key, rings, tris }
    }
    /// in das Quadrat `r` zeichnen
    pub fn paint(&self, p: &egui::Painter, r: Rect, color: Color32) {
        let s = r.width() / 100.0;
        let at = |q: &XY| egui::pos2(r.left() + q[0] as f32 * s, r.bottom() - q[1] as f32 * s);
        let mut m = egui::Mesh::default();
        for q in self.tris.iter().flatten() {
            m.colored_vertex(at(q), color);
        }
        m.indices = (0..m.vertices.len() as u32).collect();
        p.add(egui::Shape::mesh(m));
        // dünne Linie darüber: glatte Ränder
        for ring in self.rings.iter().flatten() {
            p.add(egui::Shape::closed_line(ring.iter().map(at).collect(), egui::Stroke::new(0.7, color)));
        }
    }
}

/// Gruppe der älteren Symbole (die neuen stehen in `symbols.rs`)
fn old_cat(id: &str) -> &'static str {
    match id {
        "cat" | "dog" | "fish" | "bird" | "butterfly" | "bunny" | "bone" | "paw" => "animals",
        "moon" | "drop" | "leaf" | "flower" | "tree" | "cloud" => "nature",
        _ => "signs",
    }
}

/// Umriss eines Symbols (etwa 100er-Feld, Y nach oben); leer bei unbekannter Kennung
pub fn area(id: &str) -> Multi {
    // ältere Symbole mit derselben Kennung (Krone, Note) behalten ihre Zeichnung: sie stehen in Projekten
    if symbols::known(id) && !crate::nameicons::known(id) {
        return symbols::area(id);
    }
    let m = name_gen::symbol_d(id).map(|d| name_gen::sample_path(&d)).unwrap_or_default();
    m.iter().map(|p| p.iter().map(|r| r.iter().map(|q| [q[0], q[1] + 100.0]).collect()).collect()).collect()
}

/// alle Gruppen; einmal gerechnet für das ganze Programm
pub fn library() -> &'static [(&'static str, Vec<Tile>)] {
    static T: OnceLock<Vec<(&'static str, Vec<Tile>)>> = OnceLock::new();
    T.get_or_init(|| {
        let old = name_gen::symbol_list();
        symbols::CATS
            .iter()
            .map(|cat| {
                let mut v: Vec<Tile> = old.iter().filter(|(id, _)| old_cat(id) == *cat).map(|(id, key)| Tile::new(id, key.clone())).collect();
                v.extend(symbols::ids(cat).filter(|id| !crate::nameicons::known(id)).map(|id| Tile::new(id, format!("sym.{id}"))));
                (*cat, v)
            })
            .collect()
    })
}
pub fn find(id: &str) -> Option<&'static Tile> {
    library().iter().flat_map(|c| &c.1).find(|t| t.id == id)
}

/// was in den Kacheln angeklickt wurde
pub enum Pick {
    Id(String),
    Own,
}

/// Zeichen auf dem Reiter einer Gruppe
fn face(cat: &str) -> &'static str {
    match cat {
        "animals" => "paw",
        "nature" => "clover",
        "food" => "cupcake",
        "tools" => "hammer",
        "party" => "gift",
        "hobby" => "car",
        "home" => "house",
        _ => "heart",
    }
}

/// Reiter der Gruppen, darunter die Kacheln; mit `own` am Ende das eigene SVG
pub fn picker(ui: &mut egui::Ui, tx: &Texts, own: bool) -> Option<Pick> {
    let key = egui::Id::unique("gen-symbol-cat");
    let mut cat: usize = ui.data(|d| d.get_temp(key)).unwrap_or(if own { symbols::CATS.len() - 1 } else { 0 });
    let mut hit = None;
    let width = super::form::FULL;
    // Reiter
    let n = symbols::CATS.len() as f32;
    let w = (width - 4.0 * (n - 1.0)) / n;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, c) in symbols::CATS.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), egui::Sense::click());
            let name = tx.t(&format!("sym.cat.{c}"));
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, i == cat, &name));
            let (back, col) = if i == cat { (ACCENT, Color32::WHITE) } else { (BG_INPUT, if resp.hovered() { TEXT } else { MUTED }) };
            ui.painter().rect(r, 7, back, egui::Stroke::new(1.0, if i == cat || resp.hovered() || resp.has_focus() { ACCENT } else { BORDER }), egui::StrokeKind::Inside);
            if let Some(t) = find(face(c)) {
                t.paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(24.0)), col);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(name).clicked() {
                cat = i;
                ui.data_mut(|d| d.insert_temp(key, i));
            }
        }
    });
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        let side = ((width - 4.0 * 9.0) / 10.0).floor();
        let tile = |ui: &mut egui::Ui, tip: String| {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
            let edge = if resp.hovered() || resp.has_focus() { ACCENT } else { BORDER };
            ui.painter().rect(r, 6, BG_PANEL2, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
            (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip).clicked())
        };
        for t in &library()[cat.min(symbols::CATS.len() - 1)].1 {
            let (r, clicked) = tile(ui, tx.t(&t.key));
            t.paint(ui.painter(), r.shrink(5.0), TEXT);
            if clicked {
                hit = Some(Pick::Id(t.id.clone()));
            }
        }
        if own {
            let (r, clicked) = tile(ui, tx.t("ng.ownSym"));
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "SVG\n+", egui::FontId::proportional(10.0), TEXT);
            if clicked {
                hit = Some(Pick::Own);
            }
        }
    });
    hit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// every symbol is in one group, has an outline and a name in every language
    #[test]
    fn the_library_is_complete() {
        let all: Vec<&Tile> = library().iter().flat_map(|c| &c.1).collect();
        assert!(all.len() > 200, "{}", all.len());
        println!("{} symbols", all.len());
        for (l, _) in crate::texts::LANGS {
            let tx = Texts::new(l);
            for k in all.iter().map(|t| t.key.clone()).chain(symbols::CATS.iter().map(|c| format!("sym.cat.{c}"))) {
                assert_ne!(tx.t(&k), k, "{l}");
            }
        }
        for t in &all {
            assert!(!t.tris.is_empty(), "{}", t.id);
            let b = t.rings.iter().flatten().flatten().fold([f64::MAX, f64::MIN], |b, q| [b[0].min(q[1]), b[1].max(q[1])]);
            assert!(b[0] > -8.0 && b[1] < 108.0, "{} {b:?}", t.id);
            assert_eq!(all.iter().filter(|o| o.id == t.id).count(), 1, "{}", t.id);
        }
        for (id, _) in name_gen::symbol_list() {
            assert!(find(&id).is_some(), "{id}");
        }
    }
}
