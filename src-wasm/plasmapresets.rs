//! MATERIAL-VORLAGEN FÜR PLASMA (Plasma-Bibliothek → 📋 Material-Vorlagen)
//!
//! Startwerte je Material, Blechdicke und Geräteklasse (40 A / 60 A Luftplasma mit Pilotzündung, typische
//! Hobby-Geräte). Bewusst vorsichtig aus üblichen Schneidtabellen gemittelt – jedes Gerät, jede Düse und jeder
//! Luftdruck ist anders: immer erst ein Testschnitt (Schnittbild, Schlacke unten, Schnittspalt messen).
//! Faustregeln: zu langsam = viel Schlacke unten; zu schnell = Funken nach vorn, Schnitt geht nicht durch.
//!
//! (früher src/plasmaPresets.ts.) Je Vorlage: { id ("<Material><Ampere>_<Dicke>"), mat ("mild" | "stainless" | "alu"), thick,
//! amps, speed (mm/min), kerf (Schnittspalt), pierceHeight (Einstechhöhe), pierceDelay (Einstechzeit s), cutHeight (Schneidhöhe),
//! leadIn (Anfahrlänge) – alles in mm. Der Befehl `table` {name: "plasmaPresets"} liefert { amps, presets }.

use crate::jsmath::js_num;
use serde_json::{json, Value};

/// Eine Vorlage: Material, Ampere, Blechdicke, Geschwindigkeit, Schnittspalt, Einstechzeit, Anfahrlänge.
/// Einstechhöhe 4,5 mm ab 8 mm Blech, sonst 3,8 mm; Schneidhöhe immer 1,5 mm.
fn p(mat: &str, amps: f64, thick: f64, speed: f64, kerf: f64, pierce_delay: f64, lead_in: f64) -> Value {
    json!({ "id": format!("{}{}_{}", mat, js_num(amps), js_num(thick)), "mat": mat, "thick": thick, "amps": amps, "speed": speed,
        "kerf": kerf, "pierceHeight": if thick >= 8.0 { 4.5 } else { 3.8 }, "pierceDelay": pierce_delay, "cutHeight": 1.5, "leadIn": lead_in })
}

pub fn table() -> Value {
    let presets = vec![
    p("mild", 40.0, 1.0, 4000.0, 1.3, 0.1, 3.0),
    p("mild", 40.0, 2.0, 2500.0, 1.5, 0.3, 3.0),
    p("mild", 40.0, 3.0, 1900.0, 1.6, 0.4, 4.0),
    p("mild", 40.0, 4.0, 1500.0, 1.7, 0.6, 4.0),
    p("mild", 40.0, 6.0, 900.0, 1.9, 1.0, 5.0),
    p("mild", 40.0, 8.0, 550.0, 2.1, 1.5, 6.0),
    p("mild", 60.0, 2.0, 4000.0, 1.5, 0.2, 3.0),
    p("mild", 60.0, 3.0, 3000.0, 1.6, 0.3, 4.0),
    p("mild", 60.0, 4.0, 2300.0, 1.7, 0.4, 4.0),
    p("mild", 60.0, 6.0, 1500.0, 1.9, 0.6, 5.0),
    p("mild", 60.0, 8.0, 1000.0, 2.1, 0.9, 6.0),
    p("mild", 60.0, 10.0, 700.0, 2.3, 1.2, 6.0),
    p("mild", 60.0, 12.0, 500.0, 2.5, 1.6, 7.0),
    p("stainless", 40.0, 1.0, 3200.0, 1.3, 0.1, 3.0),
    p("stainless", 40.0, 2.0, 2000.0, 1.5, 0.3, 3.0),
    p("stainless", 40.0, 3.0, 1500.0, 1.6, 0.5, 4.0),
    p("stainless", 40.0, 4.0, 1200.0, 1.7, 0.7, 4.0),
    p("stainless", 40.0, 6.0, 700.0, 1.9, 1.2, 5.0),
    p("stainless", 60.0, 2.0, 3200.0, 1.5, 0.2, 3.0),
    p("stainless", 60.0, 3.0, 2400.0, 1.6, 0.4, 4.0),
    p("stainless", 60.0, 4.0, 1800.0, 1.7, 0.5, 4.0),
    p("stainless", 60.0, 6.0, 1200.0, 1.9, 0.8, 5.0),
    p("stainless", 60.0, 8.0, 800.0, 2.1, 1.1, 6.0),
    p("stainless", 60.0, 10.0, 550.0, 2.3, 1.5, 6.0),
    p("alu", 40.0, 1.0, 4500.0, 1.5, 0.1, 3.0),
    p("alu", 40.0, 2.0, 3000.0, 1.7, 0.2, 3.0),
    p("alu", 40.0, 3.0, 2200.0, 1.8, 0.3, 4.0),
    p("alu", 40.0, 4.0, 1700.0, 1.9, 0.4, 4.0),
    p("alu", 40.0, 6.0, 1000.0, 2.1, 0.7, 5.0),
    p("alu", 60.0, 2.0, 4500.0, 1.7, 0.2, 3.0),
    p("alu", 60.0, 3.0, 3400.0, 1.8, 0.3, 4.0),
    p("alu", 60.0, 4.0, 2600.0, 1.9, 0.3, 4.0),
    p("alu", 60.0, 6.0, 1700.0, 2.1, 0.5, 5.0),
    p("alu", 60.0, 8.0, 1100.0, 2.3, 0.8, 6.0),
    p("alu", 60.0, 10.0, 750.0, 2.5, 1.1, 6.0),
    ];
    json!({ "amps": [40.0, 60.0], "presets": presets })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_complete_and_ids_unique() {
        let t = table();
        let l = t["presets"].as_array().unwrap();
        assert_eq!(l.len(), 35);
        let mut ids: Vec<&str> = l.iter().map(|x| x["id"].as_str().unwrap()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), l.len());
        assert_eq!(l[0]["id"], "mild40_1");
        assert_eq!(l[5]["pierceHeight"], 4.5); // 8 mm Blech
        assert_eq!(l[4]["pierceHeight"], 3.8);
    }
}
