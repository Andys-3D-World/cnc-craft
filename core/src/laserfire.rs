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

    /// Über 18000 aufgezeichnete Ergebnisse der Fassung vor 0.6.0: jede Leistung, die das Feld haben kann (auch unter 0, über 100, Brüche,
    /// riesige Zahlen), mit vielen Höchstwerten ($30) und mit/ohne GRBL. Die Eingaben entstehen aus derselben Zufallsfolge.
    #[test]
    fn recorded_test_fire_values() {
        use std::io::Read;
        let mut seed = 9.0f64;
        let mut rnd = || {
            seed = (seed * 1103515245.0 + 12345.0) % 2147483648.0;
            seed / 2147483648.0
        };
        let mut ps = vec![0.0, 0.05, 0.1, 0.33, 0.5, 1.0, 1.5, 2.25, 5.0, 12.345, 33.3, 50.0, 99.99, 100.0, 100.0001, 150.0, -1.0, -0.04, 1e-9, 1e21, 7.45, 0.15];
        let mut ms = vec![1.0, 10.0, 100.0, 255.0, 1000.0, 1024.0, 10000.0, 12000.0, 24000.0, 0.5, 333.3, 1e20];
        for _ in 0..3000 {
            ps.push(js_round(rnd() * 100000.0) / 1000.0);
            let whole = rnd() < 0.5;
            ms.push(if whole { js_round(rnd() * 30000.0) } else { rnd() * 5000.0 });
        }
        let f = std::fs::File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures/laserfire-pinned.json.gz")).unwrap();
        let mut text = String::new();
        flate2::read::GzDecoder::new(f).read_to_string(&mut text).unwrap();
        let want: Vec<Value> = serde_json::from_str(&text).unwrap();
        let mut i = 0;
        for (k, &percent) in ps.iter().enumerate() {
            for s_max in [ms[k % ms.len()], ms[(k * 7) % ms.len()], 1000.0] {
                for grbl in [true, false] {
                    let got = run(&json!({ "percent": percent, "sMax": s_max, "grbl": grbl })).unwrap();
                    assert_eq!(got["lines"], want[i]["lines"], "{percent} % of {s_max}, grbl {grbl}");
                    assert_eq!(got["s"].as_f64(), want[i]["s"].as_f64(), "{percent} % of {s_max}");
                    i += 1;
                }
            }
        }
        assert_eq!(i, want.len());
    }
}
