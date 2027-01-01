//! PAKET A9 im Probestück: Platine fräsen (pcbwin.rs) und die kleinen Helfer dazu. Hier nur der Zustand der Fenster
//! (ein Feld in App) und der Aufruf je Bild.
use crate::App;
use eframe::egui;

#[derive(Default)]
pub struct A9 {
    pub pcb: Option<crate::pcbwin::PcbWin>,
    pub img: crate::imgtools::ImgTools,
    pub ws: Option<crate::workshopwin::Ws>,
}

/// Befehle aus den Leisten, die das Paket bedient
pub fn works(name: &str) -> bool {
    name == "pcb" || crate::imgtools::WORKS.contains(&name)
}

impl App {
    /// Fenster des Pakets, einmal je Bild
    pub(crate) fn a9_windows(&mut self, ctx: &egui::Context) {
        self.workshop_tick();
        self.pcb_window(ctx);
        self.to_image_window(ctx);
    }

    /// Befehl aus einer Leiste; false = nicht von hier
    pub(crate) fn a9_command(&mut self, name: &str) -> bool {
        if name == "pcb" {
            self.pcb_open();
            return true;
        }
        self.img_tool(name)
    }
}
