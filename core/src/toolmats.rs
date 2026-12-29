//! WERKZEUG UND MATERIAL: wofür ein Fräser gedacht ist (Haken „Geeignet für“ in der Bibliothek). Fünf Gruppen statt der
//! 16 Materialien des Rechners: so teilen auch die Hersteller ihre Fräser ein, und mehr Haken pflegt niemand.
//! Ein Werkzeug ohne Haken ist nicht „für nichts“, sondern noch nicht eingeteilt: es passt überall und warnt nie.

use serde_json::Value;

/// Gruppen in der Reihenfolge der Knöpfe; Texte: tl.grp.<id>
pub const GROUPS: [&str; 5] = ["wood", "plastic", "alu", "brass", "steel"];

/// Gruppe eines eingebauten Materials; eigene Materialien haben keine (niemand weiß, was es ist)
pub fn group_of(material: &str) -> Option<&'static str> {
    Some(match material {
        "softwood" | "hardwood" | "mdf" | "plywood" => "wood",
        "acrylic" | "softplastic" | "pom" | "hdpe" | "foam" | "pcb" | "composite" => "plastic",
        "alu" => "alu",
        "brass" | "copper" => "brass",
        "steel" | "stainless" => "steel",
        _ => return None,
    })
}

/// Feld `mats` aufräumen: nur bekannte Gruppen, jede einmal, in fester Reihenfolge
pub fn clean(v: Option<&Value>) -> Vec<&'static str> {
    let list = v.and_then(Value::as_array);
    GROUPS.into_iter().filter(|g| list.is_some_and(|l| l.iter().any(|x| x.as_str() == Some(g)))).collect()
}

/// Passt das Werkzeug zur Gruppe? Ohne Haken immer
pub fn fits(tool: &Value, group: &str) -> bool {
    let m = clean(tool.get("mats"));
    m.is_empty() || m.contains(&group)
}

/// Ausdrücklich für anderes gedacht: Haken gesetzt, aber keiner für dieses Material
pub fn wrong_for(tool: &Value, material: &str) -> bool {
    group_of(material).is_some_and(|g| !fits(tool, g))
}

/// Wörter im Namen (klein geschrieben), die das Material nennen. Zuerst Wortteile (auch mitten im Wort: Hartholz), dann
/// Wortanfänge (sonst träfe „hout“ auch „without“)
const PARTS: [(&str, &[&str]); 5] = [
    ("wood", &["holz", "wood", "mdf", "multiplex", "madera", "legno", "drewn", "madeira", "dřev", "ahşap", "木"]),
    ("plastic", &["kunststoff", "plasti", "plásti", "plexi", "acryl", "acrílico", "acrilico", "acrylique", "pmma", "hdpe", "tworzyw", "platine", "gfk", "cfk", "akryl", "akrilik", "塑料", "亚克力"]),
    ("alu", &["铝"]),
    ("brass", &["messing", "brass", "kupfer", "copper", "bronz", "laiton", "ottone", "mosiądz", "mosaz", "pirinç", "bakır", "铜"]),
    ("steel", &["edelstahl", "baustahl", "inox", "钢"]),
];
const STARTS: [(&str, &[&str]); 5] = [
    ("wood", &["bois", "hout"]),
    ("plastic", &["pom", "pcb", "plast"]),
    ("alu", &["alu", "alü", "hliník"]),
    ("brass", &["latón", "laton", "latão", "cobre", "koper", "měď"]),
    ("steel", &["stahl", "steel", "acier", "acero", "acciaio", "staal", "stal", "aço", "ocel", "çelik"]),
];

/// Vorschlag für ein Werkzeug ohne Haken. Nur, was klar ist: ein Material im Namen, sonst Beschichtung, Spirale oder Form.
/// Leer = unklar, dann bleibt es offen. Lieber ein Haken zu viel als einer zu wenig: der löst nie einen falschen Hinweis aus
pub fn suggest(tool: &Value) -> Vec<&'static str> {
    let t = |k: &str| tool.get(k).and_then(Value::as_str).unwrap_or("");
    let name = t("name").to_lowercase();
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let named: Vec<&'static str> = GROUPS
        .into_iter()
        .filter(|g| {
            let of = |l: &[(&str, &'static [&'static str]); 5]| l.iter().find(|x| x.0 == *g).map_or(&[][..], |x| x.1);
            of(&PARTS).iter().any(|p| words.iter().any(|w| w.contains(p))) || of(&STARTS).iter().any(|p| words.iter().any(|w| w.starts_with(p)))
        })
        .collect();
    if !named.is_empty() {
        return named;
    }
    let one = tool.get("flutes").and_then(Value::as_f64) == Some(1.0);
    match (t("type"), t("coating"), t("helix")) {
        ("dragknife", ..) => vec![],
        (_, "tialn" | "altin" | "alcrn", _) => vec!["steel"],
        (_, "zrn" | "dlc", _) => vec!["plastic", "alu", "brass"],
        // andere Beschichtungen (TiN, CrN) gibt es für alles
        (_, c, _) if !matches!(c, "" | "none") => vec![],
        ("endmill", _, "compression") => vec!["wood"],
        ("endmill", _, "down") => vec!["wood", "plastic"],
        ("endmill", ..) if one => vec!["wood", "plastic", "alu", "brass"],
        ("vbit", ..) => vec!["wood", "plastic", "alu", "brass"],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_built_in_material_has_a_group() {
        for m in crate::cutdata::load_materials(&Value::Null) {
            let id = m["id"].as_str().unwrap().to_string();
            assert!(group_of(&id).is_some_and(|g| GROUPS.contains(&g)), "{id}");
        }
        assert_eq!(group_of("c_1"), None);
    }

    #[test]
    fn ticks_are_cleaned_and_no_tick_fits_everywhere() {
        assert_eq!(clean(Some(&json!(["steel", "x", "wood", "steel", 3]))), ["wood", "steel"]);
        for v in [json!(null), json!("wood"), json!({}), json!([])] {
            assert!(clean(Some(&v)).is_empty());
        }
        let none = json!({ "type": "endmill" });
        let alu = json!({ "mats": ["alu"] });
        assert!(GROUPS.iter().all(|g| fits(&none, g)));
        assert!(fits(&alu, "alu") && !fits(&alu, "wood"));
        assert!(wrong_for(&alu, "mdf") && !wrong_for(&alu, "alu") && !wrong_for(&none, "steel"));
        // eigenes Material: keine Gruppe, also kein Hinweis
        assert!(!wrong_for(&alu, "c_1"));
    }

    #[test]
    fn suggestions_only_where_it_is_clear() {
        let s = |name: &str, more: Value| {
            let mut t = json!({ "name": name, "type": "endmill", "flutes": 2, "helix": "up", "coating": "none" });
            for (k, v) in more.as_object().unwrap() {
                t[k] = v.clone();
            }
            suggest(&t)
        };
        let n = json!({});
        // der Name geht vor
        assert_eq!(s("VHM Alu Einschneider", json!({ "flutes": 1 })), ["alu"]);
        assert_eq!(s("Hartholz/MDF 6 mm", n.clone()), ["wood"]);
        assert_eq!(s("Fraise bois + laiton", n.clone()), ["wood", "brass"]);
        assert_eq!(s("Fräser für Stahl", n.clone()), ["steel"]);
        // Wörter, die nur so ähnlich aussehen; HSS-Stahl ist der Schneidstoff
        for x in ["Kristall", "without coating", "value pack", "Schnellarbeitsstahl", "6 mm Schaftfräser 2-schneidig"] {
            assert!(s(x, n.clone()).is_empty(), "{x}");
        }
        assert_eq!(s("x", json!({ "coating": "tialn", "flutes": 1 })), ["steel"]);
        assert_eq!(s("x", json!({ "coating": "zrn" })), ["plastic", "alu", "brass"]);
        assert_eq!(s("x", json!({ "helix": "compression" })), ["wood"]);
        assert!(s("x", json!({ "coating": "tin", "helix": "down" })).is_empty());
        assert!(!s("x", json!({ "flutes": 1 })).contains(&"steel"));
        assert!(s("x", json!({ "type": "dragknife", "flutes": 1 })).is_empty());
    }
}
