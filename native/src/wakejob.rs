//! RECHNER WACH HALTEN, solange die Maschine arbeitet (syncAwake in src/machine.ts) – hier bleibt auch der Bildschirm
//! an: Beim Bildschirmschoner riss bei einem Nutzer die USB-Verbindung mitten im Job ab (Issue 17), und Stopp soll zu
//! sehen bleiben. Geschaltet wird nur beim Wechsel; nach dem Job gilt wieder die Einstellung des Rechners.
use crate::App;

#[derive(Default)]
pub struct Wake {
    on: bool,
}

impl Wake {
    /// `want` = es wird gerade gearbeitet. Ergebnis false: Wachhalten hat nicht geklappt (einmal je Job)
    fn step(&mut self, want: bool, set: impl Fn(bool) -> bool) -> bool {
        if want == self.on {
            return true;
        }
        self.on = want;
        set(want) || !want
    }
}

impl App {
    /// jedes Bild nach dem Abholen der Nachrichten: Job, Werkzeugwechsel, Antasten oder Senden an den Plotter
    pub(crate) fn awake_frame(&mut self) {
        let want = self.link.has_job() || self.link.job.is_some() || self.tc.busy() || self.probe.busy() || self.plot.sending() || self.slots.any_job();
        if !self.wake.step(want, crate::awake::set_screen) {
            self.log(self.tx.t("m.awakeFail"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn switches_only_when_the_work_starts_or_ends() {
        let calls = RefCell::new(vec![]);
        let set = |on: bool| {
            calls.borrow_mut().push(on);
            true
        };
        let mut w = Wake::default();
        for want in [false, true, true, true, false, false, true] {
            assert!(w.step(want, set));
        }
        assert_eq!(*calls.borrow(), [true, false, true]);
    }

    #[test]
    fn a_failure_is_reported_once_per_job() {
        let mut w = Wake::default();
        assert!(!w.step(true, |_| false));
        assert!(w.step(true, |_| false));
        assert!(w.step(false, |_| false));
        assert!(!w.step(true, |_| false));
    }
}
