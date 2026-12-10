//! MATERIAL-VORLAGEN FÜR DEN LASER (Laser-Bibliothek → „Vorlagen“)
//!
//! Startwerte je Material, Dicke und Arbeit (schneiden / gravieren) für einen Bezugs-Laser:
//! Diode 10 W (optische Leistung), CO2 50 W und Faserlaser 30 W (gütegeschaltet, Galvo – Metall markieren/gravieren).
//! Für den eigenen Laser wird umgerechnet:
//!  - schneiden: gleiche Leistung %, Geschwindigkeit im Verhältnis der Watt (gleiche Energie pro mm);
//!    wird es langsamer als sinnvoll, gibt es stattdessen mehr Durchgänge
//!  - gravieren: gleiche Geschwindigkeit, Leistung % im umgekehrten Verhältnis der Watt;
//!    reicht 100 % nicht, wird langsamer graviert
//! Bewusst vorsichtige Richtwerte aus üblichen Tabellen – immer erst mit dem Material-Testraster prüfen.
//!
//! (früher src/laserPresets.ts; die Umrechnung auf den eigenen Laser steht in src-tauri/src/rules.rs, presetValues.)
//! Je Vorlage: { id, mat (Schlüssel für llib.mat.<mat>), thick (mm, 0 = Gravur ohne Dicke), op ("cut" | "engrave"),
//! diode / co2 / fiber: [Leistung %, Geschwindigkeit mm/min, Durchgänge] am Bezugs-Laser (fehlt = für diese Laserart nicht
//! geeignet), note (i18n-Schlüssel für einen Hinweis, z. B. nur dunkles Acryl) }. Der Befehl `table` {name: "laserPresets"}
//! liefert { kinds, refWatt, lineInterval, presets }.

/// Bezugs-Laser: Leistung in Watt je Laserart (Diode 10 W optisch, CO2 50 W, Faser 30 W)
const REF_WATT: &[(&str, f64)] = &[("diode", 10.0), ("co2", 50.0), ("fiber", 30.0)];
/// Üblicher Linienabstand beim Gravieren (mm)
const LINE_INTERVAL: &[(&str, f64)] = &[("diode", 0.08), ("co2", 0.1), ("fiber", 0.03)];

const PRESETS: &[&str] = &[
    r##"{"id":"ply3c","mat":"plywood","thick":3,"op":"cut","diode":[100,300,1],"co2":[60,900,1]}"##,
    r##"{"id":"ply4c","mat":"plywood","thick":4,"op":"cut","diode":[100,300,2],"co2":[65,720,1]}"##,
    r##"{"id":"ply6c","mat":"plywood","thick":6,"op":"cut","diode":[100,200,3],"co2":[75,480,1]}"##,
    r##"{"id":"plye","mat":"plywood","thick":0,"op":"engrave","diode":[40,3000,1],"co2":[25,18000,1]}"##,
    r##"{"id":"hw3c","mat":"hardwood","thick":3,"op":"cut","diode":[100,200,2],"co2":[70,600,1]}"##,
    r##"{"id":"hwe","mat":"hardwood","thick":0,"op":"engrave","diode":[50,2500,1],"co2":[30,15000,1]}"##,
    r##"{"id":"mdf3c","mat":"mdf","thick":3,"op":"cut","diode":[100,200,2],"co2":[65,720,1]}"##,
    r##"{"id":"mdfe","mat":"mdf","thick":0,"op":"engrave","diode":[35,3000,1],"co2":[25,15000,1]}"##,
    r##"{"id":"acr3c","mat":"acrylic","thick":3,"op":"cut","diode":[100,120,3],"co2":[65,900,1],"note":"llib.pre.noteAcryl"}"##,
    r##"{"id":"acre","mat":"acrylic","thick":0,"op":"engrave","diode":[60,2000,1],"co2":[20,18000,1],"note":"llib.pre.noteAcryl"}"##,
    r##"{"id":"card2c","mat":"cardboard","thick":2,"op":"cut","diode":[100,900,1],"co2":[25,1800,1]}"##,
    r##"{"id":"pap0c","mat":"paper","thick":0.2,"op":"cut","diode":[30,1500,1],"co2":[10,3000,1]}"##,
    r##"{"id":"lea2c","mat":"leather","thick":2,"op":"cut","diode":[100,400,2],"co2":[60,900,1],"note":"llib.pre.noteLeather"}"##,
    r##"{"id":"leae","mat":"leather","thick":0,"op":"engrave","diode":[30,3000,1],"co2":[20,12000,1],"note":"llib.pre.noteLeather"}"##,
    r##"{"id":"cork3c","mat":"cork","thick":3,"op":"cut","diode":[100,600,1],"co2":[30,1500,1]}"##,
    r##"{"id":"felt3c","mat":"felt","thick":3,"op":"cut","diode":[100,600,1],"co2":[30,1800,1]}"##,
    r##"{"id":"slatee","mat":"slate","thick":0,"op":"engrave","diode":[80,2000,1],"co2":[30,12000,1],"fiber":[40,60000,1]}"##,
    r##"{"id":"glasse","mat":"glass","thick":0,"op":"engrave","co2":[30,6000,1],"note":"llib.pre.noteGlass"}"##,
    r##"{"id":"anoe","mat":"anodized","thick":0,"op":"engrave","diode":[60,3000,1],"co2":[40,12000,1],"fiber":[25,120000,1]}"##,
    // Faserlaser (Metall): Werte für 30 W, Frequenz siehe Hinweis
    r##"{"id":"sse","mat":"stainless","thick":0,"op":"engrave","fiber":[60,60000,1],"note":"llib.pre.noteFiber"}"##,
    r##"{"id":"ssd","mat":"stainlessDeep","thick":0,"op":"engrave","fiber":[100,30000,5],"note":"llib.pre.noteFiberDeep"}"##,
    r##"{"id":"ste","mat":"mildsteel","thick":0,"op":"engrave","fiber":[70,60000,1],"note":"llib.pre.noteFiber"}"##,
    r##"{"id":"ale","mat":"aluminium","thick":0,"op":"engrave","fiber":[80,60000,1],"note":"llib.pre.noteFiber"}"##,
    r##"{"id":"bre","mat":"brass","thick":0,"op":"engrave","fiber":[80,48000,1],"note":"llib.pre.noteFiber"}"##,
    r##"{"id":"cue","mat":"copper","thick":0,"op":"engrave","fiber":[100,30000,2],"note":"llib.pre.noteFiber"}"##,
    r##"{"id":"tie","mat":"titanium","thick":0,"op":"engrave","fiber":[40,60000,1],"note":"llib.pre.noteFiber"}"##,
    r##"{"id":"abse","mat":"abs","thick":0,"op":"engrave","fiber":[30,90000,1],"note":"llib.pre.noteFiberPlastic"}"##,
];

fn list(items: &[&str]) -> Result<serde_json::Value, String> {
    items
        .iter()
        .map(|s| serde_json::from_str::<serde_json::Value>(s).map_err(|e| format!("laserPresets: {e}")))
        .collect::<Result<Vec<_>, _>>()
        .map(serde_json::Value::Array)
}

fn by_kind(t: &[(&str, f64)]) -> serde_json::Value {
    let mut m = serde_json::Map::new();
    for (k, v) in t {
        m.insert((*k).to_string(), serde_json::json!(*v));
    }
    serde_json::Value::Object(m)
}

pub fn table() -> Result<serde_json::Value, String> {
    Ok(serde_json::json!({
        "kinds": ["diode", "co2", "fiber"],
        "refWatt": by_kind(REF_WATT),
        "lineInterval": by_kind(LINE_INTERVAL),
        "presets": list(PRESETS)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_parse_ids_unique_and_every_kind_has_a_value() {
        let t = table().unwrap();
        let p = t["presets"].as_array().unwrap();
        assert_eq!(p.len(), 27);
        let mut ids: Vec<&str> = p.iter().map(|x| x["id"].as_str().unwrap()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), p.len());
        for x in p {
            assert!(["diode", "co2", "fiber"].iter().any(|k| x.get(*k).is_some()), "{}", x["id"]);
        }
        assert!(p.iter().filter(|x| x.get("fiber").is_some()).count() >= 8);
    }
}
