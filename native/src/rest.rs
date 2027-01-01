//! RESTLICHE STÜCKE DER APP in einem Aufruf aus der Zeichenschleife (main.rs), damit main.rs nur wenige Zeilen braucht:
//! Testkarte ablesen (tcardread.rs), Platte nach dem Job (platejob.rs) …
use crate::App;
use eframe::egui;

#[derive(Default)]
pub struct Rest {
    /// gemerkte Ansicht schon geholt (remember.rs)
    started: bool,
    /// Fenster „Testkarte ablesen“
    pub card: Option<crate::tcardread::CardRead>,
    /// Material-Platte nach einem Job und die Frage beim Start
    pub plate: crate::platejob::PlateJob,
    /// Simulation: Funde der geöffneten Datei (simfind.rs)
    pub found: crate::simtab::find::Found,
    /// Konsole: gleiche Zeilen zählen (conlog.rs)
    pub repeat: crate::conlog::Repeat,
    /// Fenster „Fehler melden“
    pub bug: Option<crate::bugwin::BugWin>,
    /// Hinweis nach mehreren fertigen Jobs
    pub tip: crate::supporttip::Tip,
    /// Fenster „Meine Maschine melden“ und die Frage danach (okwin.rs)
    pub ok: Option<crate::okwin::OkWin>,
    pub ok_ask: Option<crate::okwin::Ask>,
    /// „Das wird nicht gefräst“ und was davon zuletzt weggeklickt wurde (fitwin.rs)
    pub fit: Option<crate::fitwin::FitWin>,
    pub fit_seen: Vec<crate::toolfit::Row>,
    pub fit_note: crate::fitwin::Note,
    /// Werkzeugreihe in der Zeichnung
    pub rack: crate::rackview::Rack,
    /// Fräsen + Laser: Felder und Messen des Laser-Kopfs (laserstepui.rs)
    pub step: crate::laserstepui::StepUi,
}

impl App {
    pub(crate) fn rest_windows(&mut self, ctx: &egui::Context) {
        if !std::mem::replace(&mut self.rest.started, true) && std::env::var_os("CNC_NATIVE_SHOW").or_else(|| std::env::var_os("CNC_NATIVE_SCENE")).is_none() {
            self.setup.sub = crate::remember::sub_of(crate::settings::Settings::load().get(crate::remember::KEY_SETUP).as_deref());
        }
        self.rack_frame();
        self.plate_job_frame(ctx);
        self.card_read_window(ctx);
        self.support_tip(ctx);
        self.ok_ask(ctx);
        self.ok_window(ctx);
        self.fit_window(ctx);
        self.bug_window(ctx);
    }
}
