//! EMOJI → EIGENE SYMBOLE: die Zuordnung (früher GROUPS und ICON_COLORS in src/ui/emojiMap.ts)
//!
//! Bunte System-Emojis sehen auf Windows, Mac und Linux jedes Mal anders aus und passen nicht zur Oberfläche. In allen Texten
//! bleiben sie als einfache Zeichen stehen (auch in den Übersetzungen); beim Anzeigen ersetzt src/ui/emojiIcons.ts sie durch das
//! passende Symbol aus icons.rs. Schlichte Textzeichen (Pfeile, ✓, ✕, ▲ …) gehören zur Schrift und bleiben.
//!
//! Der Befehl `table` {name: "emoji"} liefert { icons: { <Emoji-Zeichen>: <Symbolname> } in der Reihenfolge der Tabelle,
//! colors: { <Symbolname>: <Farbe> } }. Das Zerlegen der Texte macht src/ui/emojiMap.ts.

/// Symbolname und die Emoji-Zeichen, die dazu gehören
const GROUPS: &[(&str, &str)] = &[
    ("play", "▶"), ("pause", "⏸"), ("stop", "⏹"), ("record", "⏺🔴"), ("next", "⏭"), ("prev", "⏮"), ("eject", "⏏"), ("check", "✔"), ("xmark", "❌"), ("warning", "⚠"), ("forbidden", "⛔🛑"), ("checkCircle", "✅"),
    ("plus", "➕"), ("arrowUp", "⬆"), ("arrowDown", "⬇"), ("wave", "〰"), ("sun", "☀"), ("moon", "🌙"), ("coffee", "☕"), ("recycle", "♻"), ("gear", "⚙"), ("bolt", "⚡"), ("fullscreen", "⛶"), ("cut", "✂"), ("pan", "✋"),
    ("pencil", "✎✏✒"), ("sparkle", "✨🆕🎉"), ("snow", "❄"), ("heart", "❤💖"), ("spiral", "🌀"), ("globe", "🌐"), ("thermo", "🌡"), ("leaf", "🌿"), ("sliders", "🎛"), ("camera", "🎥📷📸"), ("palette", "🎨"), ("clap", "🎬"),
    ("target", "🎯"), ("dice", "🎲"), ("mountain", "🏔🪨"), ("home", "🏠"), ("factory", "🏭"), ("bug", "🐞"), ("eye", "👁"), ("bulb", "💡"), ("drop", "💧"), ("wind", "💨"), ("cost", "💶"), ("save", "💾"), ("open", "📁📂"),
    ("file", "📄📜📰🧾"), ("clipboard", "📋"), ("pin", "📍"), ("scale", "📏"), ("setSquare", "📐"), ("books", "📚"), ("antenna", "📡"), ("export", "📤"), ("import", "📥"), ("boxgen", "📦"), ("wifi", "📶"), ("shuffle", "🔀"),
    ("refresh", "🔁🔄"), ("plug", "🔌"), ("search", "🔍🔎"), ("lock", "🔒"), ("unlock", "🔓"), ("bell", "🔔"), ("link", "🔗"), ("radio", "🔘"), ("text", "🔤"), ("flame", "🔥"), ("laser", "🔦"), ("wrench", "🔧"), ("screw", "🔩"),
    ("rect", "🔲"), ("diamond", "🔷"), ("triangleDown", "🔻"), ("hole", "🕳"), ("monitor", "🖥"), ("printer", "🖨"), ("image", "🖼"), ("cabinet", "🗄"), ("clear", "🗑"), ("map", "🗺"), ("smile", "🙂"), ("rocket", "🚀"),
    ("siren", "🚨"), ("door", "🚪"), ("endmill", "🛠"), ("robot", "🤖"), ("foot", "🦶"), ("view3d", "🧊"), ("puzzle", "🧩"), ("flask", "🧪"), ("compass", "🧭"), ("calc", "🧮"), ("brick", "🧱"), ("wood", "🪵"), ("star", "⭐"), ("info", "ℹ"),
];

/// Symbole, die ihre Bedeutung über die Farbe mittragen; alle anderen nehmen die Textfarbe an
const ICON_COLORS: &[(&str, &str)] = &[("heart", "#e8445a"), ("warning", "#f5a524"), ("forbidden", "#e5484d"), ("xmark", "#e5484d"), ("siren", "#e5484d"), ("checkCircle", "#3ccf4e"), ("flame", "#f76707")];

pub fn table() -> serde_json::Value {
    let mut icons = serde_json::Map::new();
    for (name, list) in GROUPS {
        for ch in list.chars() {
            icons.insert(ch.to_string(), serde_json::Value::String((*name).to_string()));
        }
    }
    let mut colors = serde_json::Map::new();
    for (k, v) in ICON_COLORS {
        colors.insert((*k).to_string(), serde_json::Value::String((*v).to_string()));
    }
    serde_json::json!({ "icons": icons, "colors": colors })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_emoji_points_to_an_icon_that_exists() {
        let t = table();
        let icons = t["icons"].as_object().unwrap();
        assert_eq!(icons.len(), 117);
        let have = crate::icons::all();
        for (ch, name) in icons {
            assert!(have.get(name.as_str().unwrap()).is_some(), "{ch} → {name}");
        }
        for name in t["colors"].as_object().unwrap().keys() {
            assert!(have.get(name.as_str()).is_some(), "{name}");
        }
    }
}
