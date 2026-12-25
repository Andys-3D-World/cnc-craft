//! DARF JETZT VON HAND GEFAHREN ODER GESTARTET WERDEN? – nur die Entscheidung, ohne Fenster (Regeln wie src-ui/connw.rs und
//! src-ui/jobrun.rs): während Antasten, Spannplatz-Fahrt, Einstellungen schreiben, Werkzeugwechsel oder Makro bewegt kein
//! Knopf daneben die Maschine, und ein Job startet nicht. Die Pause eines Jobs (Werkzeugwechsel von Hand) ist erlaubt –
//! ob die Steuerung dann wirklich steht, entscheidet mach.rs `hand_ok`.
use crate::App;

/// Was gerade läuft
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Busy {
    /// Antasten, Nullpunkt- oder Spannplatz-Ablauf
    pub probe: bool,
    /// Werkzeugwechsel fährt oder misst (nicht: wartet auf den Wechsel von Hand)
    pub tool: bool,
    pub macros: bool,
    /// Einstellungen ($…) werden gerade geschrieben oder gelesen
    pub settings: bool,
    /// Rahmen abfahren, Auftrag hier starten, Test-Schuss
    pub frame: bool,
}

impl Busy {
    /// Text-Schlüssel, warum nichts anderes fahren oder starten darf; None = frei
    pub fn why(&self) -> Option<&'static str> {
        if self.tool {
            Some("tc.useDialog")
        } else if self.probe {
            Some("pr.running")
        } else if self.macros || self.frame {
            Some("macro.block.busy")
        } else if self.settings {
            Some("nat.busy.settings")
        } else {
            None
        }
    }
}

/// Braucht ein Knopf unter „Status & Position“ freie Bahn? Entsperren und Reset gehen immer (sie fahren nichts)
pub fn button_moves(id: &str) -> bool {
    !matches!(id, "unlock" | "reset")
}

/// Darf der Knopf in diesem Zustand? Nullpunkt und „0,0“ nur im Stillstand, Referenzfahrt auch im Alarm (update_buttons)
pub fn button_state_ok(id: &str, state: &str) -> bool {
    let h = state.split(':').next().unwrap_or("");
    match id {
        "home" => matches!(h, "Idle" | "Alarm" | ""),
        "zeroXY" | "zeroZ" | "gotoZero" | "zeroUndo" => h == "Idle",
        _ => true,
    }
}

/// Zeilen für „0,0“: erst Z hoch (unter 5 mm), dann XY auf 0 – Z fährt nie von selbst nach unten. In der Pause eines Jobs
/// als Jog-Fahrt: G20/G21, G90/G91 und der Vorschub des Jobs bleiben so unberührt
pub fn goto_zero_lines(z_low: bool, in_job: bool, feed: f64) -> Vec<String> {
    let f = crate::jsmath::js_num(feed);
    match (in_job, z_low) {
        (true, true) => vec![format!("$J=G21 G90 Z5 F{f}"), format!("$J=G21 G90 X0 Y0 F{f}")],
        (true, false) => vec![format!("$J=G21 G90 X0 Y0 F{f}")],
        (false, true) => vec!["G21 G90 G0 Z5".into(), "G21 G90 G0 X0 Y0".into()],
        (false, false) => vec!["G21 G90 G0 X0 Y0".into()],
    }
}

impl App {
    pub(crate) fn busy_now(&self) -> Busy {
        Busy {
            probe: self.probe.moving() || self.places.busy(),
            tool: self.tc.busy(),
            macros: self.b3.mac.running(),
            settings: self.sp.busy(),
            frame: self.jt_running() || self.sp_firing(),
        }
    }

    /// Fährt, misst oder wartet gerade ein Ablauf, neben dem kein anderer Knopf fahren, schalten oder den Nullpunkt ändern
    /// darf? Auch das Holen/Ablegen aus dem Magazin, das zwischen zwei Schritten auf einen Klick wartet (Zustand „Idle“)
    pub(crate) fn sequence_now(&self) -> bool {
        self.probe.busy() || self.runner.busy() || self.busy_now() != Busy::default()
    }

    /// Läuft an einer Maschine (auch im Hintergrund) oder am Plotter etwas, das man jederzeit anhalten können muss?
    pub(crate) fn motion_now(&self) -> bool {
        self.slots.any_working() || self.motion_here()
    }

    /// … an der ausgewählten Maschine oder am Plotter?
    pub(crate) fn motion_here(&self) -> bool {
        let st = self.link.state.split(':').next().unwrap_or("");
        self.link.has_job()
            || self.link.job.is_some()
            || self.busy_now() != Busy::default()
            || self.runner.busy()
            || self.runner.card_writing()
            || self.plot.sending()
            || (self.link.connected() && matches!(st, "Run" | "Jog" | "Home" | "Hold" | "Door"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_moves_next_to_a_running_sequence() {
        assert_eq!(Busy::default().why(), None);
        assert_eq!(Busy { probe: true, ..Default::default() }.why(), Some("pr.running"));
        assert_eq!(Busy { tool: true, probe: true, ..Default::default() }.why(), Some("tc.useDialog"));
        assert_eq!(Busy { macros: true, ..Default::default() }.why(), Some("macro.block.busy"));
        assert_eq!(Busy { frame: true, ..Default::default() }.why(), Some("macro.block.busy"));
        assert_eq!(Busy { settings: true, ..Default::default() }.why(), Some("nat.busy.settings"));
        assert!(!button_moves("unlock") && !button_moves("reset"));
        assert!(button_moves("home") && button_moves("zeroXY") && button_moves("gotoZero"));
    }

    /// A change with the tool magazine without a job waits for clicks between its steps (the board says "Idle"): no macro,
    /// spindle, zero move or gamepad in between
    #[test]
    fn nothing_slips_between_the_steps_of_a_tool_change() {
        let mut t = crate::slots::tests::app();
        let _b = t.connect("/dev/cu.a");
        assert!(!t.app.sequence_now() && !t.app.gpad_ctx(&t.ctx.clone()).busy);
        t.app.link.firmware = Some("FluidNC v3.7.17".into());
        assert!(t.app.gpad_ctx(&t.ctx.clone()).unsure, "FluidNC that was never homed");
        t.app.tc.hold_for_test(true);
        assert!(t.app.sequence_now() && t.app.gpad_ctx(&t.ctx.clone()).busy);
        assert_eq!(t.app.macro_blocked(), "busy");
        t.app.zero_home_click(&t.ctx.clone());
        assert!(t.app.st.log.last().is_some_and(|l| l.contains(&t.app.tx.t("tc.useDialog"))), "{:?}", t.app.st.log.last());
        t.app.tc.hold_for_test(false);
        assert_eq!(t.app.macro_blocked(), "");
    }

    #[test]
    fn zero_only_at_rest_home_also_in_alarm() {
        for id in ["zeroXY", "zeroZ", "gotoZero"] {
            assert!(button_state_ok(id, "Idle"));
            for s in ["Run", "Hold:0", "Alarm", "Jog", "Home", "Check", ""] {
                assert!(!button_state_ok(id, s), "{id} {s}");
            }
        }
        assert!(button_state_ok("home", "Alarm") && button_state_ok("home", "Idle"));
        assert!(!button_state_ok("home", "Run") && !button_state_ok("home", "Hold:1"));
        assert!(button_state_ok("unlock", "Alarm") && button_state_ok("reset", "Run"));
    }

    #[test]
    fn goto_zero_lifts_first_and_leaves_the_modes_of_a_paused_job_alone() {
        assert_eq!(goto_zero_lines(true, false, 1000.0), vec!["G21 G90 G0 Z5", "G21 G90 G0 X0 Y0"]);
        assert_eq!(goto_zero_lines(false, false, 1000.0), vec!["G21 G90 G0 X0 Y0"]);
        assert_eq!(goto_zero_lines(true, true, 1500.0), vec!["$J=G21 G90 Z5 F1500", "$J=G21 G90 X0 Y0 F1500"]);
        assert!(goto_zero_lines(false, true, 800.0).iter().all(|l| l.starts_with("$J=")));
    }
}
