//! SYMBOLE FÜR DEN NAMEN-GENERATOR (selbst gezeichnet, frei wie das ganze Programm)
//!
//! Einfache Umrisse im 100er-Feld (SVG-Pfad, y nach unten) – wie die Formen-Bibliothek (shapelib.rs).
//! Jeder weitere Teilpfad (M …) ist ein Loch (z. B. ein Auge). Namen: ng.ic.<id> in den Sprachdateien.
//!
//! (früher src/editor/nameIcons.ts.) Je Eintrag: { id, d (SVG-Pfad) }. Der Befehl `table` {name: "nameIcons"} liefert die Liste.

const NAME_ICONS: &[&str] = &[
    r##"{"id":"cat","d":"M20 42 L18 8 L40 26 Q50 23 60 26 L82 8 L80 42 C90 62 78 90 50 90 C22 90 10 62 20 42 Z M36 50 C41 50 42 60 36 60 C31 60 31 50 36 50 Z M64 50 C69 50 69 60 64 60 C59 60 59 50 64 50 Z"}"##,
    r##"{"id":"dog","d":"M30 20 C42 12 58 12 70 20 C80 14 94 22 92 40 C91 52 84 60 78 58 C80 80 66 92 50 92 C34 92 20 80 22 58 C16 60 9 52 8 40 C6 22 20 14 30 20 Z M38 46 C42 46 42 54 38 54 C34 54 34 46 38 46 Z M62 46 C66 46 66 54 62 54 C58 54 58 46 62 46 Z"}"##,
    r##"{"id":"fish","d":"M6 50 C20 24 56 20 72 44 L94 26 L88 50 L94 74 L72 56 C56 80 20 76 6 50 Z M26 44 C30 44 30 52 26 52 C22 52 22 44 26 44 Z"}"##,
    r##"{"id":"bird","d":"M8 62 C16 44 36 38 52 46 C54 26 70 16 84 22 L98 26 L86 32 C92 56 76 78 50 78 C32 78 16 72 8 62 Z M74 28 C77 28 77 34 74 34 C71 34 71 28 74 28 Z"}"##,
    r##"{"id":"butterfly","d":"M50 34 C42 6 4 4 8 34 C10 50 30 52 44 50 C26 58 20 90 40 88 C48 87 49 72 50 62 C51 72 52 87 60 88 C80 90 74 58 56 50 C70 52 90 50 92 34 C96 4 58 6 50 34 Z"}"##,
    r##"{"id":"bunny","d":"M36 50 C26 34 26 6 34 6 C42 6 44 30 46 44 Q50 43 54 44 C56 30 58 6 66 6 C74 6 74 34 64 50 C82 58 82 92 50 92 C18 92 18 58 36 50 Z M40 64 C43 64 43 70 40 70 C37 70 37 64 40 64 Z M60 64 C63 64 63 70 60 70 C57 70 57 64 60 64 Z"}"##,
    r##"{"id":"crown","d":"M10 82 L14 30 L32 54 L50 18 L68 54 L86 30 L90 82 Z"}"##,
    r##"{"id":"note","d":"M58 8 L66 8 C68 24 86 30 82 50 C78 36 72 32 66 30 L66 74 C66 88 52 96 40 90 C30 85 34 70 48 67 C52 66 56 67 58 69 Z"}"##,
    r##"{"id":"bone","d":"M24 36 C10 24 26 8 36 24 L64 24 C74 8 90 24 76 36 L76 40 C90 52 74 68 64 52 L36 52 C26 68 10 52 24 40 Z"}"##,
    r##"{"id":"anchor","d":"M46 10 C46 4 54 4 54 10 L54 14 C60 16 60 26 54 28 L54 34 L66 34 L66 42 L54 42 L54 80 C66 78 76 70 80 58 L72 58 L86 44 L92 62 L86 60 C82 78 66 90 50 90 C34 90 18 78 14 60 L8 62 L14 44 L28 58 L20 58 C24 70 34 78 46 80 L46 42 L34 42 L34 34 L46 34 L46 28 C40 26 40 16 46 14 Z M50 18 C53 18 53 24 50 24 C47 24 47 18 50 18 Z"}"##,
];

fn list(items: &[&str]) -> Result<serde_json::Value, String> {
    items
        .iter()
        .map(|s| serde_json::from_str::<serde_json::Value>(s).map_err(|e| format!("nameIcons: {e}")))
        .collect::<Result<Vec<_>, _>>()
        .map(serde_json::Value::Array)
}

/// gibt es das Symbol hier? (Kennung)
pub fn known(id: &str) -> bool {
    NAME_ICONS.iter().any(|s| s.contains(&format!("\"id\":\"{id}\"")))
}

pub fn table() -> Result<serde_json::Value, String> {
    list(NAME_ICONS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_parse_and_are_closed_paths() {
        let t = table().unwrap();
        let l = t.as_array().unwrap();
        assert_eq!(l.len(), 10);
        assert!(known("crown") && known("note") && !known("frog") && !known(""));
        for x in l {
            let d = x["d"].as_str().unwrap();
            assert!(d.starts_with('M') && d.trim_end().ends_with('Z'), "{}", x["id"]);
        }
    }
}
