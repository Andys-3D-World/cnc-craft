//! FENSTER VERDECKT ODER KLEIN GEMACHT: eframe zeichnet dann nicht mehr (`App::ui` ruht), nur `App::logic` läuft weiter. Alles,
//! was eine laufende Maschine braucht – Meldungen, Alarm, Werkzeugwechsel, Antasten, Makros, Spannplätze, Einstellungen –
//! geht darum hier weiter. Es beginnt dabei nichts: ein vorbereiteter Start wird beendet, gehaltenes Fahren losgelassen, und
//! Fragen warten, bis das Fenster wieder zu sehen ist.
use crate::run::Phase;
use crate::App;
use eframe::egui;
use std::time::Duration;

/// wie oft im Hintergrund nachgesehen wird, solange eine Maschine verbunden ist (Ereignisse wecken dazu von selbst)
const LOOK: Duration = Duration::from_millis(100);

/// Ein Start, der ohne weiteren Klick losgehen könnte, endet mit dem Verdecken; offene Fragen bleiben stehen
pub fn ends_hidden(p: &Phase) -> bool {
    matches!(p, Phase::Reading { .. } | Phase::Wcs)
}

impl App {
    pub(crate) fn hidden_poll(&mut self, ctx: &egui::Context) {
        // dieselbe Reihenfolge wie in `ui`, ohne Fenster
        self.machine_tick(ctx);
        self.probe_poll(ctx);
        self.tc_tick(ctx);
        self.spindle_poll(ctx);
        self.light_poll(ctx);
        self.macro_poll(ctx);
        self.sp_poll(ctx);
        self.places_poll();
        self.jt_poll();
        self.sg_tick(ctx);
        self.card_tick(ctx);
        // Stopp vom Handy (phonewin.rs)
        self.phone_frame();
        if self.hold_active() {
            self.hold_release(ctx);
        }
        if self.runner.pending.as_ref().is_some_and(|p| ends_hidden(&p.phase)) {
            let out = self.runner.cancel(&mut self.link, &self.tx);
            for l in out {
                self.log(l);
            }
        }
        if self.link.connected() || self.slots.any_connected() {
            ctx.request_repaint_after(LOOK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_never_goes_on_behind_a_hidden_window() {
        assert!(ends_hidden(&Phase::Reading { id: 1, until: std::time::Instant::now() }));
        assert!(ends_hidden(&Phase::Wcs));
        // diese warten auf einen Klick
        assert!(!ends_hidden(&Phase::LatheAsk));
        assert!(!ends_hidden(&Phase::Checklist { kind: "mill".into(), ticks: vec![] }));
        assert!(!ends_hidden(&Phase::LimitAsk { list: vec![] }));
    }
}
