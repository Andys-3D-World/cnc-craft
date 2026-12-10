//! TABELLEN FÜRS FENSTER: die Daten (Symbole, Maschinenprofile, Schriften …) liegen in Rust; das Fenster holt sich jede
//! Tabelle einmal mit dem Befehl `table` {name} und merkt sie sich. Jede Tabelle steht in ihrer eigenen Datei.

use serde_json::Value;

pub fn get(a: &Value) -> Result<Value, String> {
    let name = a.get("name").and_then(|v| v.as_str()).ok_or("table: name")?;
    match name {
        "icons" => Ok(crate::icons::all()),
        "profiles" => crate::profiles::profiles(),
        "brands" => crate::profiles::brands(),
        "fonts" => crate::fonttable::bundled(),
        "posts" => crate::posts::posts(),
        "lathePresets" => Ok(crate::lathepresets::presets()),
        "drives" => Ok(crate::geargen::drives_table()),
        "laserPresets" => crate::laserpresets::table(),
        "plasmaPresets" => Ok(crate::plasmapresets::table()),
        "nameIcons" => crate::nameicons::table(),
        "gcodeRef" => Ok(crate::gcoderef::table()),
        "emoji" => Ok(crate::emojimap::table()),
        _ => Err(format!("table: unknown table {name}")),
    }
}
