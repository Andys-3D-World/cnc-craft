//! DREHBANK: gängige Werkzeuge zum Übernehmen (früher src/lathe/lathePresets.ts). Geometrie nach ISO (Plattenform =
//! Spitzenwinkel, Halter = Einstellwinkel), Zustellung und Vorschub sind vorsichtige Startwerte für kleine Drehbänke –
//! die Packung der Platte geht vor. Der Befehl `table` {name: "lathePresets"} liefert die Liste ans Fenster.
//!
//! Je Eintrag: { group, name, tool: { type, hand, nose, kappa, eps, width, dia, ap, feed, vcPct } }.
//! Bohrstangen und Gewindestähle haben dazu reach (nutzbare Länge) bzw. pMin/pMax (Steigungen der Platte).
//! group: rough | finish | neutral | left | hss | groove | bore | thread | threadIn | drill.

use crate::jsmath::{js_num, js_round};
use serde_json::{json, Value};

/// Wendeplatte / Halter: Gruppe, Name, Hand (R schneidet zum Futter hin, L vom Futter weg, N neutral), Einstellwinkel kappa,
/// Spitzenwinkel eps, Schneidenradius nose, Zustellung ap, Vorschub feed (mm je Umdrehung), Schnittgeschwindigkeit in %
fn turn(group: &str, name: &str, hand: &str, kappa: f64, eps: f64, nose: f64, ap: f64, feed: f64, vc_pct: f64) -> Value {
    json!({ "group": group, "name": name, "tool": { "type": "turn", "hand": hand, "nose": nose, "kappa": kappa, "eps": eps,
        "width": 0.0, "dia": 0.0, "ap": ap, "feed": feed, "vcPct": vc_pct } })
}

/// Stechmeißel: Name, Stechbreite, Zustellung (Spanbruch-Schritt), Vorschub, Schnittgeschwindigkeit in %
fn groove(name: &str, width: f64, ap: f64, feed: f64, vc_pct: f64) -> Value {
    json!({ "group": "groove", "name": name, "tool": { "type": "groove", "hand": "N", "nose": 0.0, "kappa": 90.0, "eps": 0.0,
        "width": width, "dia": 0.0, "ap": ap, "feed": feed, "vcPct": vc_pct } })
}

/// Bohrstange für CCMT 0602: kleinste Bohrung (der größte Wert, den ein Hersteller nennt), Länge etwa 4 × Schaft
fn bore(name: &str, nose: f64, dia: f64, reach: f64, ap: f64, feed: f64) -> Value {
    json!({ "group": "bore", "name": name, "tool": { "type": "bore", "hand": "R", "nose": nose, "kappa": 95.0, "eps": 80.0,
        "width": 0.0, "dia": dia, "reach": reach, "ap": ap, "feed": feed, "vcPct": 80.0 } })
}

/// Gewindeplatte 60° (Teilprofil): Spitzenradius, Abstand der Spitze zur Seite der Platte, Steigungen. Bei Innengewinden
/// dazu kleinste Bohrung und Länge des Halters. Maße aus Hersteller-Katalogen; ap = erster Durchgang
fn thread(name: &str, nose: f64, width: f64, pitch: [f64; 2], hole: Option<[f64; 2]>) -> Value {
    let kind = if hole.is_some() { "threadIn" } else { "thread" };
    let mut t = json!({ "type": kind, "hand": "N", "nose": nose, "kappa": 90.0, "eps": 60.0, "width": width, "dia": 0.0,
        "pMin": pitch[0], "pMax": pitch[1], "ap": if hole.is_some() { 0.15 } else { 0.2 }, "feed": 0.05, "vcPct": 60.0 });
    if let Some([dia, reach]) = hole {
        t["dia"] = json!(dia);
        t["reach"] = json!(reach);
    }
    json!({ "group": kind, "name": name, "tool": t })
}

/// HSS-Bohrer: Zustellung und Vorschub wachsen mit dem Durchmesser (wie in JavaScript gerundet)
fn drill(dia: f64, vc_pct: f64) -> Value {
    let ap = (js_round(dia * 0.5 * 10.0) / 10.0).max(1.0);
    let feed = js_round(0.12f64.min(dia * 0.01).max(0.02) * 100.0) / 100.0;
    json!({ "group": "drill", "name": format!("HSS {} mm", js_num(dia)), "tool": { "type": "drill", "hand": "N", "nose": 0.0,
        "kappa": 90.0, "eps": 0.0, "width": 0.0, "dia": dia, "ap": ap, "feed": feed, "vcPct": vc_pct } })
}

pub fn presets() -> Value {
    let mut out: Vec<Value> = Vec::new();
    out.push(turn("rough", "SCLCR · CCMT 060204", "R", 95.0, 80.0, 0.4, 0.5, 0.1, 100.0));
    out.push(turn("rough", "SCLCR · CCMT 09T304", "R", 95.0, 80.0, 0.4, 0.8, 0.12, 100.0));
    out.push(turn("rough", "SCLCR · CCMT 09T308", "R", 95.0, 80.0, 0.8, 1.0, 0.15, 100.0));
    out.push(turn("rough", "MWLNR · WNMG 080404", "R", 95.0, 80.0, 0.4, 1.0, 0.15, 100.0));
    out.push(turn("rough", "MWLNR · WNMG 080408", "R", 95.0, 80.0, 0.8, 1.2, 0.18, 100.0));
    out.push(turn("rough", "STGCR · TCMT 110204", "R", 91.0, 60.0, 0.4, 0.5, 0.1, 100.0));
    out.push(turn("finish", "SDJCR · DCMT 070202", "R", 93.0, 55.0, 0.2, 0.25, 0.05, 120.0));
    out.push(turn("finish", "SDJCR · DCMT 070204", "R", 93.0, 55.0, 0.4, 0.3, 0.08, 120.0));
    out.push(turn("finish", "SDJCR · DCMT 11T304", "R", 93.0, 55.0, 0.4, 0.4, 0.08, 120.0));
    out.push(turn("finish", "SVJCR · VCMT 110302", "R", 93.0, 35.0, 0.2, 0.2, 0.05, 120.0));
    out.push(turn("finish", "SVJCR · VCMT 110304", "R", 93.0, 35.0, 0.4, 0.25, 0.07, 120.0));
    out.push(turn("finish", "SCLCR · CCGT 060202 (Alu)", "R", 95.0, 80.0, 0.2, 0.3, 0.06, 130.0));
    out.push(turn("neutral", "SDNCN · DCMT 070204", "N", 62.5, 55.0, 0.4, 0.3, 0.07, 110.0));
    out.push(turn("neutral", "SVVCN · VCMT 110304", "N", 72.5, 35.0, 0.4, 0.2, 0.06, 110.0));
    out.push(turn("neutral", "SSDCN · SCMT 09T304", "N", 45.0, 90.0, 0.4, 0.4, 0.1, 100.0));
    out.push(turn("left", "SCLCL · CCMT 060204", "L", 95.0, 80.0, 0.4, 0.5, 0.1, 100.0));
    out.push(turn("left", "SDJCL · DCMT 070204", "L", 93.0, 55.0, 0.4, 0.3, 0.08, 120.0));
    out.push(turn("hss", "HSS 80°", "R", 93.0, 80.0, 0.3, 0.3, 0.06, 35.0));
    out.push(turn("hss", "HSS 60°", "N", 60.0, 60.0, 0.2, 0.15, 0.04, 35.0));
    out.push(turn("hss", "HSS 80° L", "L", 93.0, 80.0, 0.3, 0.3, 0.06, 35.0));
    out.push(groove("MGMN 150 · 1.5 mm", 1.5, 0.6, 0.03, 40.0));
    out.push(groove("MGMN 200 · 2 mm", 2.0, 0.8, 0.03, 40.0));
    out.push(groove("MGMN 300 · 3 mm", 3.0, 1.0, 0.04, 40.0));
    out.push(groove("MGMN 400 · 4 mm", 4.0, 1.0, 0.05, 40.0));
    out.push(groove("HSS 2 mm", 2.0, 0.4, 0.02, 20.0));
    out.push(bore("S08K-SCLCR06 · CCMT 060202", 0.2, 10.5, 32.0, 0.2, 0.04));
    out.push(bore("S08K-SCLCR06 · CCMT 060204", 0.4, 10.5, 32.0, 0.3, 0.05));
    out.push(bore("S10K-SCLCR06 · CCMT 060204", 0.4, 13.0, 40.0, 0.4, 0.06));
    out.push(bore("S12M-SCLCR06 · CCMT 060204", 0.4, 16.0, 48.0, 0.5, 0.08));
    out.push(thread("11ER A60", 0.05, 0.9, [0.5, 1.5], None));
    out.push(thread("16ER A60", 0.05, 0.9, [0.5, 1.5], None));
    out.push(thread("16ER AG60", 0.06, 1.7, [0.5, 3.0], None));
    out.push(thread("16ER G60", 0.25, 1.7, [1.75, 3.0], None));
    out.push(thread("SIR0005H06 · 06IR A60", 0.05, 0.6, [0.5, 1.25], Some([6.4, 12.0])));
    out.push(thread("SIR0007K08 · 08IR A60", 0.05, 0.7, [0.5, 1.5], Some([8.0, 18.0])));
    out.push(thread("SNR0010K11 · 11IR A60", 0.05, 0.9, [0.5, 1.5], Some([12.0, 25.0])));
    out.push(thread("SNR0013L11 · 11IR A60", 0.05, 0.9, [0.5, 1.5], Some([15.0, 32.5])));
    out.push(thread("SNR0016M16 · 16IR AG60", 0.06, 1.7, [0.5, 3.0], Some([19.0, 40.0])));
    for d in [3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0] {
        out.push(drill(d, 25.0));
    }
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_complete() {
        let v = presets();
        let l = v.as_array().unwrap();
        assert_eq!(l.len(), 45);
        assert_eq!(l[0]["name"], "SCLCR · CCMT 060204");
        assert_eq!(l[0]["tool"]["vcPct"], 100.0);
        assert_eq!(l[l.len() - 1]["name"], "HSS 12 mm");
        assert_eq!(l[l.len() - 1]["tool"]["ap"], 6.0);
        assert_eq!(l[l.len() - 1]["tool"]["feed"], 0.12);
    }
}
