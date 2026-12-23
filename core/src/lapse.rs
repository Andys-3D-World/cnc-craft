//! ZEITRAFFER der Kamera: wann das nächste Bild fällig ist, wie lang das Video wird und welcher Auftrag gerade
//! aufgenommen wird. Nur Rechnung – Bilder und Datei: native/src/camrec.rs, Ablauf: camwin.rs `lapse_tick`.
//! Schickt nichts an die Maschine.

use serde_json::Value;
use std::collections::BTreeSet;

/// Bilder je Sekunde im fertigen Video
pub const FPS: f64 = 25.0;
/// Abstand der Bilder in Sekunden: von, bis, Vorgabe
pub const EVERY: [f64; 3] = [1.0, 600.0, 5.0];

/// Abstand aus den Kamera-Einstellungen
pub fn every(cam: &Value) -> f64 {
    cam["lapseEvery"].as_f64().filter(|v| v.is_finite()).unwrap_or(EVERY[2]).clamp(EVERY[0], EVERY[1])
}
/// so lang wird das Video (s) für `secs` Sekunden Arbeit
pub fn video_secs(secs: f64, every: f64) -> f64 {
    (secs / every.max(EVERY[0])).floor() / FPS
}

/// Takt der Bilder; Zeiten in Sekunden seit dem Start
#[derive(Clone, Copy, Debug)]
pub struct Beat {
    every: f64,
    next: f64,
}
impl Beat {
    pub fn new(every: f64) -> Beat {
        Beat { every, next: 0.0 }
    }
    /// Sekunden bis zum nächsten Bild, 0 = jetzt
    pub fn wait(&self, t: f64) -> f64 {
        (self.next - t).max(0.0)
    }
    /// Bild ist da: im Takt bleiben; war die Kamera länger weg, die verpassten nicht nachholen
    pub fn taken(&mut self, t: f64) {
        self.next += self.every;
        if self.next <= t {
            self.next = t + self.every;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Nothing,
    Start,
    Stop,
}
/// „Bei jedem Auftrag von selbst“: fängt mit dem Auftrag an und hört mit ihm auf. Eine Kamera, mehrere Maschinen:
/// aufgenommen wird der Auftrag, der zuerst lief
#[derive(Default, Debug)]
pub struct Auto {
    /// Maschine (Platz), deren Auftrag gerade aufgenommen wird
    pub slot: Option<u64>,
    /// von Hand beendet oder nicht gelungen: bis dieser Auftrag zu Ende ist nicht wieder anfangen
    skip: BTreeSet<u64>,
}
impl Auto {
    /// `want` = eingeschaltet, `rec` = es läuft eine Aufnahme (auch von Hand), `jobs` = Plätze mit laufendem Auftrag
    pub fn step(&mut self, want: bool, rec: bool, jobs: &[u64]) -> Do {
        self.skip.retain(|s| jobs.contains(s));
        if let Some(s) = self.slot {
            if rec && jobs.contains(&s) {
                return Do::Nothing;
            }
            self.slot = None;
            if rec {
                return Do::Stop;
            }
            self.skip.insert(s);
            return Do::Nothing;
        }
        match jobs.iter().find(|s| !self.skip.contains(s)) {
            Some(&s) if want && !rec => {
                self.slot = Some(s);
                Do::Start
            }
            _ => Do::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pictures_keep_their_beat() {
        let mut b = Beat::new(5.0);
        assert_eq!(b.wait(0.0), 0.0);
        b.taken(0.3);
        // im Takt: 5,0 – nicht 5,3
        assert!((b.wait(1.0) - 4.0).abs() < 1e-9);
        b.taken(5.2);
        assert!((b.wait(6.0) - 4.0).abs() < 1e-9);
        // eine Minute ohne Bild: danach ein Bild, nicht zwölf
        b.taken(70.0);
        assert!((b.wait(70.0) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn length_of_the_video() {
        // eine Stunde, alle 5 s: 720 Bilder = 28,8 s
        assert!((video_secs(3600.0, 5.0) - 28.8).abs() < 1e-9);
        assert_eq!(every(&json!({})), 5.0);
        assert_eq!(every(&json!({ "lapseEvery": 0 })), 1.0);
        assert_eq!(every(&json!({ "lapseEvery": "x" })), 5.0);
    }

    #[test]
    fn starts_and_ends_with_the_job() {
        let mut a = Auto::default();
        assert_eq!(a.step(true, false, &[]), Do::Nothing);
        assert_eq!(a.step(false, false, &[1]), Do::Nothing);
        assert_eq!(a.step(true, false, &[1]), Do::Start);
        // zweite Maschine fängt an: es bleibt beim ersten Auftrag
        assert_eq!(a.step(true, true, &[1, 2]), Do::Nothing);
        assert_eq!(a.step(true, true, &[2]), Do::Stop);
        assert_eq!(a.step(true, false, &[2]), Do::Start);
    }

    #[test]
    fn ended_by_hand_stays_ended_for_this_job() {
        let mut a = Auto::default();
        assert_eq!(a.step(true, false, &[1]), Do::Start);
        assert_eq!(a.step(true, true, &[1]), Do::Nothing);
        for _ in 0..3 {
            assert_eq!(a.step(true, false, &[1]), Do::Nothing);
        }
        // nächster Auftrag: wieder
        assert_eq!(a.step(true, false, &[]), Do::Nothing);
        assert_eq!(a.step(true, false, &[1]), Do::Start);
        // eine Aufnahme von Hand wird nie angefasst
        let mut a = Auto::default();
        assert_eq!(a.step(true, true, &[1]), Do::Nothing);
        assert_eq!(a.step(true, true, &[]), Do::Nothing);
    }
}
