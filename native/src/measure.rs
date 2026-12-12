//! BEMASSUNG UND BEDINGUNGEN WIE IN DER APP: Bemaßung, Linie bemaßen, Bedingung
//! (src-ui/dimtool.rs, contool.rs; Rechnungen editmath.rs, sketchsolve.rs). Messen selbst steht in drawtools.rs.
//! Noch leer: die Haken für shell.rs stehen schon (Maus, Zeichnen, Tasten, Abbrechen).
use crate::App;
use eframe::egui::{self, Rect, Response};

#[derive(Default)]
pub struct MeasureState {}

impl App {
    /// Maus auf der Zeichenfläche bei Bemaßung, Linie bemaßen, Bedingung (und Auswahl: Maßzahlen/Zeichen anklicken)
    pub fn ms_input(&mut self, _ui: &egui::Ui, _resp: &Response, _vr: Rect) -> bool {
        false
    }
    /// Maße und Zeichen der Bedingungen über der Zeichnung (immer)
    pub fn ms_overlay(&self, _p: &egui::Painter, _vr: Rect) {}
    /// Taste (Entf, Enter): true = verbraucht
    pub fn ms_key(&mut self, _key: &str) -> bool {
        false
    }
    pub fn ms_cancel(&mut self) {
        let _ = &mut self.ms;
    }
    pub fn ms_escape(&mut self) -> bool {
        false
    }
    /// andere Art der Bedingung gewählt (Leiste)
    pub fn ms_kind_changed(&mut self) {}
}
