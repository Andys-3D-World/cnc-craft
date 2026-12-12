//! KURVEN-WERKZEUGE WIE IN DER APP: Kurve zeichnen (Stift), Punkte bearbeiten, Stutzen, Verlängern, Ecke
//! (src-ui/bezedit.rs, trimtool.rs, cornertool.rs; Rechnungen editmath.rs, trim.rs, snapgeom.rs).
//! Noch leer: die Haken für shell.rs stehen schon (Maus, Zeichnen, Tasten, Abbrechen).
use crate::App;
use eframe::egui::{self, Rect, Response};

#[derive(Default)]
pub struct CurveState {}

impl App {
    /// Maus auf der Zeichenfläche bei Stift, Punkte, Stutzen, Verlängern, Ecke
    pub fn cv_input(&mut self, _ui: &egui::Ui, _resp: &Response, _vr: Rect) {}
    /// Vorschau und Knoten über der Zeichnung
    pub fn cv_overlay(&self, _p: &egui::Painter, _vr: Rect) {}
    /// Taste beim Kurven-Werkzeug (Entf, Enter): true = verbraucht
    pub fn cv_key(&mut self, _key: &str) -> bool {
        false
    }
    /// Werkzeug wechseln: Laufendes verwerfen
    pub fn cv_cancel(&mut self) {
        let _ = &mut self.cv;
    }
    /// Escape: true = etwas abgebrochen
    pub fn cv_escape(&mut self) -> bool {
        false
    }
}
