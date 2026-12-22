//! G-CODE NACHSCHLAGEN (ohne Oberfläche): welche Befehle es gibt, welche GRBL kennt (früher GCODE_REF in src/gcodeRef.ts).
//! Die Texte stehen in den Sprachdateien unter „gref.<Kennung>“; das Einfärben der Zeilen bleibt in src/gcodeRef.ts.
//!
//! Stand GRBL 1.1:  yes = kennt GRBL   conv = kennt GRBL nicht, CNC Craft wandelt es um oder hält selbst an
//!                  no = kennt GRBL nicht (grblHAL, FluidNC oder große Steuerungen können manches davon)
//!
//! Je Eintrag: { id, code, group ("move" | "plane" | "pos" | "cycle" | "tool" | "m" | "word"), support, example? }.
//! Die Kennung ist der Code ohne Sonderzeichen („G38.2“ → „G38_2“), außer sie wird ausdrücklich angegeben.
//! Der Befehl `table` {name: "gcodeRef"} liefert die Liste.

use serde_json::{json, Value};

fn e(code: &str, group: &str, support: &str, example: Option<&str>, id: Option<&str>) -> Value {
    let id = match id {
        Some(i) => i.to_string(),
        None => code.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect(),
    };
    let mut v = json!({ "id": id, "code": code, "group": group, "support": support });
    if let Some(x) = example {
        v["example"] = json!(x);
    }
    v
}

pub fn table() -> Value {
    Value::Array(vec![
    e("G0", "move", "yes", Some("G0 X10 Y20"), None),
    e("G1", "move", "yes", Some("G1 X50 F600"), None),
    e("G2", "move", "yes", Some("G2 X20 Y0 I10 J0"), None),
    e("G3", "move", "yes", Some("G3 X20 Y0 R10"), None),
    e("G4", "move", "yes", Some("G4 P2"), None),
    e("G38.2", "move", "yes", Some("G38.2 Z-20 F100"), None),
    e("G17", "plane", "yes", None, None),
    e("G18", "plane", "yes", None, None),
    e("G19", "plane", "yes", None, None),
    e("G20", "plane", "yes", None, None),
    e("G21", "plane", "yes", None, None),
    e("G90", "plane", "yes", None, None),
    e("G91", "plane", "yes", None, None),
    e("G90.1", "plane", "no", None, None),
    e("G91.1", "plane", "yes", None, None),
    e("G93", "plane", "yes", None, None),
    e("G94", "plane", "yes", None, None),
    e("G10", "pos", "yes", Some("G10 L20 P1 X0 Y0"), None),
    e("G28", "pos", "yes", None, None),
    e("G30", "pos", "yes", None, None),
    e("G53", "pos", "yes", Some("G53 G0 Z0"), None),
    e("G54", "pos", "yes", None, None),
    e("G92", "pos", "yes", Some("G92 X0 Y0"), None),
    e("G92.1", "pos", "yes", None, None),
    e("G73", "cycle", "conv", None, None),
    e("G81", "cycle", "conv", Some("G98 G81 X10 Y10 Z-5 R2 F100"), None),
    e("G82", "cycle", "conv", None, None),
    e("G83", "cycle", "conv", Some("G83 Z-20 R2 Q3 F100"), None),
    e("G84", "cycle", "conv", None, None),
    e("G85", "cycle", "conv", None, None),
    e("G80", "cycle", "yes", None, None),
    e("G98", "cycle", "conv", None, None),
    e("G99", "cycle", "conv", None, None),
    e("G40", "tool", "yes", None, None),
    e("G41", "tool", "no", None, None),
    e("G42", "tool", "no", None, None),
    e("G43", "tool", "no", None, None),
    e("G43.1", "tool", "yes", None, None),
    e("G49", "tool", "yes", None, None),
    e("G61", "tool", "yes", None, None),
    e("G64", "tool", "no", None, None),
    e("G68", "tool", "no", None, None),
    e("M0", "m", "yes", None, None),
    e("M1", "m", "yes", None, None),
    e("M2", "m", "yes", None, None),
    e("M3", "m", "yes", Some("M3 S12000"), None),
    e("M4", "m", "yes", None, None),
    e("M5", "m", "yes", None, None),
    e("M6", "m", "conv", Some("M6 T2"), None),
    e("M7", "m", "yes", None, None),
    e("M8", "m", "yes", None, None),
    e("M9", "m", "yes", None, None),
    e("M30", "m", "yes", None, None),
    e("M98", "m", "no", None, None),
    e("M99", "m", "no", None, None),
    e("X", "word", "yes", None, None),
    e("Y", "word", "yes", None, None),
    e("Z", "word", "yes", None, None),
    e("A", "word", "no", None, None),
    e("I", "word", "yes", None, None),
    e("J", "word", "yes", None, None),
    e("K", "word", "yes", None, None),
    e("R", "word", "yes", None, None),
    e("F", "word", "yes", Some("F800"), None),
    e("S", "word", "yes", Some("S12000"), None),
    e("T", "word", "yes", Some("T1"), None),
    e("P", "word", "yes", None, None),
    e("Q", "word", "yes", None, None),
    e("L", "word", "yes", None, None),
    e("N", "word", "yes", Some("N100"), None),
    e("( )", "word", "yes", Some("(text)"), Some("comment")),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_complete_and_ids_unique() {
        let t = table();
        let l = t.as_array().unwrap();
        assert_eq!(l.len(), 71);
        let mut ids: Vec<&str> = l.iter().map(|x| x["id"].as_str().unwrap()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), l.len());
        assert_eq!(l[5]["id"], "G38_2");
        assert_eq!(l[l.len() - 1]["id"], "comment");
    }
}
