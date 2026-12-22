//! PROGRAMM IN DER STEUERUNG PRÜFEN (Prüfmodus `$C` der GRBL-Familie) – die Entscheidungen ohne Port und Threads.
//! machine.rs fragt hier, ob ein Programm geprüft werden darf, ob der Prüfmodus bestätigt ist und ob er am Ende wieder
//! verlassen werden muss; die Fehler sammelt es in `Found`.
//!
//! Was der Prüfmodus tut, steht in den Quellen der Firmware selbst:
//! - GRBL 1.1 (https://github.com/gnea/grbl, grbl/system.c `case 'C'`): einschalten nur aus Idle (sonst error:8,
//!   „Requires no alarm mode“), Antwort `[MSG:Enabled]`; ausschalten = `mc_reset()` + `[MSG:Disabled]`, danach meldet sich
//!   GRBL neu (Startzeile). motion_control.c: `mc_line` kehrt im Prüfmodus vor dem Planer zurück („prevent motion by
//!   blocking planner. Soft limits still work“), `mc_dwell` und das Antasten ebenso; spindle_control.c und
//!   coolant_control.c schalten nichts; gcode.c: M0/M1 halten nicht an. Statusbericht `<Check|…>` (report.c).
//!   Wiki: https://github.com/gnea/grbl/wiki/Grbl-v1.1-Commands („$C - Check gcode mode … does not move any of the axes,
//!   ignores dwells, and powers off the spindle and coolant … When toggled off, Grbl will perform an automatic soft-reset“)
//! - grblHAL (https://github.com/grblHAL/core, system.c `check_mode`, motion_control.c `mc_line`/`mc_dwell`): gleich.
//! - FluidNC (https://github.com/bdring/FluidNC, ProcessSettings.cpp `toggle_check_mode` = `$C` / `$GCode/Check`,
//!   MotionControl.cpp, GCode.cpp): gleich, ausschalten ebenfalls mit Reset.
//! - Grbl_ESP32 (Firmware der MKS-Boards, https://github.com/bdring/Grbl_Esp32, ProcessSettings.cpp `toggle_check_mode`).
//!
//! ABER: was die Steuerung speichert oder schaltet, ohne dafür zu fahren, tut sie auch im Prüfmodus. G10 L2/L20 und
//! G28.1/G30.1 schreiben Nullpunkte in den Speicher (GRBL gcode.c und grblHAL gcode.c: `settings_write_coord_data` ohne
//! Abfrage des Modus), grblHAL speichert G92, FluidNC schaltet M62–M65 (GCode.cpp, `io_control` ohne Abfrage).
//! Programme mit solchen Zeilen (und mit $-Befehlen) prüft CNC Craft darum nicht – lieber gar nicht als mit Folgen.
use crate::grbl::{clean_line, words};
use std::time::{Duration, Instant};

/// So lange darf es dauern, bis der Statusbericht „Check“ meldet – sonst geht nichts hinaus
pub const CONFIRM: Duration = Duration::from_secs(2);
/// So lange wird am Ende auf den Neustart nach dem zweiten `$C` gewartet
pub const LEAVE: Duration = Duration::from_secs(3);
/// So viele Fehler kommen mit Zeile in die Zusammenfassung (gezählt werden alle)
pub const LISTED: usize = 100;

/// Erste Zeile, die im Prüfmodus trotzdem etwas tun würde: (Index in `lines`, Grund). Gründe: "sys" ($-Befehl),
/// "offset" (G10, G28.1, G30.1, G92 …), "io" (M62–M68)
pub fn refused_line(lines: &[String]) -> Option<(usize, &'static str)> {
    for (i, l) in lines.iter().enumerate() {
        let Some(c) = clean_line(l) else { continue };
        if c.starts_with('$') || c.starts_with('[') {
            return Some((i, "sys"));
        }
        for (letter, v) in words(&c) {
            let near = |x: f64| (v - x).abs() < 1e-6;
            if letter == 'G' && (near(10.0) || near(28.1) || near(30.1) || (v >= 92.0 - 1e-6 && v < 93.0)) {
                return Some((i, "offset"));
            }
            if letter == 'M' && (62.0 - 1e-6..=68.0 + 1e-6).contains(&v) && v.fract().abs() < 1e-6 {
                return Some((i, "io"));
            }
        }
    }
    None
}

/// Prüfmodus einschalten: was bisher zurückkam
#[derive(Debug, Clone)]
pub struct Enter {
    /// Nummer der Handzeile `$C`
    pub id: u64,
    pub since: Instant,
    /// Antwort auf `$C`: Some(None) = ok, Some(Some(n)) = error:n
    pub ack: Option<Option<i32>>,
    /// ein Statusbericht nach dem `$C` meldete „Check“
    pub seen_check: bool,
    /// Stopp gedrückt, Neustart oder Alarm des Boards: abbrechen
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnterStep {
    Wait,
    /// `$C` mit ok beantwortet und der Status sagt „Check“: jetzt (und erst jetzt) darf die erste Zeile hinaus
    Confirmed,
    Refused(i32),
    Timeout,
    Cancelled,
}

impl Enter {
    pub fn new(id: u64, now: Instant) -> Enter {
        Enter { id, since: now, ack: None, seen_check: false, cancelled: false }
    }
    pub fn step(&self, now: Instant) -> EnterStep {
        if self.cancelled {
            return EnterStep::Cancelled;
        }
        if let Some(Some(code)) = self.ack {
            return EnterStep::Refused(code);
        }
        if self.ack == Some(None) && self.seen_check {
            return EnterStep::Confirmed;
        }
        if now.duration_since(self.since) > CONFIRM {
            return EnterStep::Timeout;
        }
        EnterStep::Wait
    }
}

/// Am Ende: nur wer noch im Prüfmodus ist, bekommt das zweite `$C` (es schaltet um – bei Idle schaltete es ihn EIN)
pub fn must_leave(state: &str) -> bool {
    state == "Check"
}

/// Darf eine Zeile des Prüf-Laufs hinaus? Nur solange der letzte Statusbericht „Check“ sagt: hat die Steuerung den
/// Prüfmodus verlassen, würde sie die Zeilen wirklich fahren
pub fn may_send(state: &str) -> bool {
    state == "Check"
}

/// Was der Prüf-Lauf gefunden hat: (Index der gesendeten Zeile, Fehlernummer), die ersten `LISTED`, und alle gezählt
#[derive(Debug, Clone, Default)]
pub struct Found {
    pub list: Vec<(usize, i32)>,
    pub count: usize,
    /// am Ende: zweites `$C` geschickt, seit wann
    pub leaving: Option<Instant>,
}

impl Found {
    pub fn add(&mut self, idx: usize, code: i32) {
        self.count += 1;
        if self.list.len() < LISTED {
            self.list.push((idx, code));
        }
    }
    /// `"check":{…}` für das Ereignis am Ende; `line(i)` = Text der gesendeten Zeile
    pub fn json(&self, left: bool, line: impl Fn(usize) -> String) -> String {
        let list: Vec<String> = self
            .list
            .iter()
            .map(|&(i, c)| format!("{{\"index\":{},\"code\":{},\"line\":{}}}", i, c, crate::machine::jstr(&line(i))))
            .collect();
        format!("{{\"left\":{},\"count\":{},\"list\":[{}]}}", left, self.count, list.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lines_that_act_in_check_mode_are_refused() {
        assert_eq!(refused_line(&v(&["G21", "G90", "G0 Z5", "M3 S1000", "G1 X1 F100", "M5", "M30"])), None);
        // Kommentare zählen nicht, Werkzeugwechsel geht ohnehin nicht hinaus
        assert_eq!(refused_line(&v(&["(G10 L20 im Kommentar)", "G1 X1 ; G92", "M0 (TOOL CHANGE)", "M6 T2", "G28", "G30", "G53 G0 Z0"])), None);
        assert_eq!(refused_line(&v(&["G21", "G10 L20 P0 X0 Y0"])), Some((1, "offset")));
        assert_eq!(refused_line(&v(&["g10l2p1x0"])), Some((0, "offset")));
        assert_eq!(refused_line(&v(&["G0 X1", "G28.1"])), Some((1, "offset")));
        assert_eq!(refused_line(&v(&["G30.1"])), Some((0, "offset")));
        assert_eq!(refused_line(&v(&["G90 G92 Z0"])), Some((0, "offset")));
        assert_eq!(refused_line(&v(&["G92.1"])), Some((0, "offset")));
        assert_eq!(refused_line(&v(&["M64 P0"])), Some((0, "io")));
        assert_eq!(refused_line(&v(&["M62 P1", "M65 P1"])), Some((0, "io")));
        assert_eq!(refused_line(&v(&["M68 E0 Q50"])), Some((0, "io")));
        assert_eq!(refused_line(&v(&["G1 X1", "$H"])), Some((1, "sys")));
        assert_eq!(refused_line(&v(&["$J=G91 X1 F100"])), Some((0, "sys")));
        assert_eq!(refused_line(&v(&["[ESP220]/a.nc"])), Some((0, "sys")));
        // nah dran, aber harmlos
        assert_eq!(refused_line(&v(&["G1 X10 Y92", "M61 Q1", "M69", "G28 X0", "G91.1", "S10000 M3"])), None);
    }

    #[test]
    fn entering_needs_ok_and_check_status_in_time() {
        let t0 = Instant::now();
        let mut e = Enter::new(7, t0);
        assert_eq!(e.step(t0), EnterStep::Wait);
        // nur der Status ohne ok: noch nicht
        e.seen_check = true;
        assert_eq!(e.step(t0), EnterStep::Wait);
        e.ack = Some(None);
        assert_eq!(e.step(t0), EnterStep::Confirmed);
        // nur ok, kein Status „Check“: nach der Frist nichts senden
        let mut e = Enter::new(7, t0);
        e.ack = Some(None);
        assert_eq!(e.step(t0 + Duration::from_millis(500)), EnterStep::Wait);
        assert_eq!(e.step(t0 + CONFIRM + Duration::from_millis(1)), EnterStep::Timeout);
        // abgelehnt (z. B. error:8 – nicht im Leerlauf)
        let mut e = Enter::new(7, t0);
        e.ack = Some(Some(8));
        e.seen_check = true;
        assert_eq!(e.step(t0), EnterStep::Refused(8));
        // Stopp geht vor allem
        e.cancelled = true;
        assert_eq!(e.step(t0), EnterStep::Cancelled);
    }

    #[test]
    fn leaving_and_sending_depend_on_the_state() {
        assert!(must_leave("Check"));
        for s in ["Idle", "Alarm", "Run", "Hold", ""] {
            assert!(!must_leave(s), "{s}");
            assert!(!may_send(s), "{s}");
        }
        assert!(may_send("Check"));
    }

    #[test]
    fn found_lists_the_first_and_counts_all() {
        let mut f = Found::default();
        for i in 0..(LISTED + 5) {
            f.add(i, 20);
        }
        assert_eq!(f.count, LISTED + 5);
        assert_eq!(f.list.len(), LISTED);
        let mut g = Found::default();
        g.add(3, 33);
        assert_eq!(g.json(true, |i| format!("G1 X\"{i}")), r#"{"left":true,"count":1,"list":[{"index":3,"code":33,"line":"G1 X\"3"}]}"#);
        assert_eq!(Found::default().json(false, |_| String::new()), r#"{"left":false,"count":0,"list":[]}"#);
    }
}
