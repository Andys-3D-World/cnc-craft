//! LASER-TESTSCHUSS: S-Wert und Befehle – wie laserFireTs in src/laserFire.ts bisher (vorher laserTestS / fireLines
//! in ui/spindlePanel.ts), Zeichen für Zeichen (tests/laserFireRust.test.ts vergleicht beide).
//!
//! WICHTIG: Nur die Rechnung. Gefeuert wird nur, solange der Knopf gedrückt ist, mit Zeitgrenze – das bleibt im
//! Fenster (spindlePanel.ts, startFire/stopFire) und darf nie auf Rust warten.

use crate::gcodesim::{mn, mx};
use crate::jsmath::{js_num, js_round};
use serde_json::{json, Value};

/// Leistung in % → S-Wert (auf 0,1 gerundet)
pub fn test_s(percent: f64, s_max: f64) -> f64 {
    let p = mx(0.0, mn(100.0, percent));
    js_round(p / 100.0 * s_max * 10.0) / 10.0
}

/// Befehle zum Feuern im Stillstand (GRBL-Lasermodus feuert mit M3 nur im G1-Modus)
pub fn fire_lines(s: f64, grbl: bool) -> Vec<String> {
    let m3 = format!("M3 S{}", js_num(s));
    if grbl {
        vec!["G1 F100".into(), m3]
    } else {
        vec![m3]
    }
}

/// Befehl "laser_fire": {percent, sMax, grbl} → {s, lines}
pub fn run(a: &Value) -> Result<Value, String> {
    let f = |k: &str| a.get(k).and_then(|v| v.as_f64()).ok_or_else(|| format!("laser_fire: {k}"));
    let grbl = a.get("grbl").and_then(|v| v.as_bool()).ok_or("laser_fire: grbl")?;
    let s = test_s(f("percent")?, f("sMax")?);
    Ok(json!({ "s": s, "lines": fire_lines(s, grbl) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_to_s_and_lines() {
        assert_eq!(test_s(1.0, 1000.0), 10.0);
        assert_eq!(test_s(150.0, 1000.0), 1000.0);
        assert_eq!(test_s(-5.0, 1000.0), 0.0);
        assert_eq!(test_s(0.33, 255.0), 0.8);
        assert_eq!(fire_lines(12.5, true), ["G1 F100", "M3 S12.5"]);
        assert_eq!(fire_lines(10.0, false), ["M3 S10"]);
    }
}
