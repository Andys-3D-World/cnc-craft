//! Befehle des Pakets „3D wie die App“ (Körper, 3D-Ansicht, zweiseitig): welche gehen, wohin sie führen.
use crate::App;

/// Befehle, die das Probestück hier schon kann
pub const WORKS: [&str; 2] = ["extrude", "body3d"];

pub fn works(name: &str) -> bool {
    WORKS.contains(&name)
}

impl App {
    /// Befehl aus einer Leiste; false = nicht von hier
    pub(crate) fn a6b_command(&mut self, name: &str) -> bool {
        match name {
            // wie edcmd.rs: „Auswahl hochziehen“ legt gleich einen Schritt an, „3D-Körper“ öffnet nur
            "extrude" => self.body_open(true),
            "body3d" => self.body_open(false),
            _ => return false,
        }
        true
    }
}
