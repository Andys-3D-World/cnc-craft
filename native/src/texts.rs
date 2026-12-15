//! TEXTE: dieselben Sprachdateien wie die App (src/i18n/lang/*.json, gleiche Schlüssel). Platzhalter `{name}` wie dort;
//! die erlaubten Auszeichnungen (`<b>`, `<br>`) werden zu einfachem Text.
use serde_json::{Map, Value};

pub const LANGS: [(&str, &str); 7] = [
    ("de", "Deutsch"),
    ("en", "English"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
];

fn file(lang: &str) -> &'static str {
    match lang {
        "de" => include_str!("../../src/i18n/lang/de.json"),
        "fr" => include_str!("../../src/i18n/lang/fr.json"),
        "es" => include_str!("../../src/i18n/lang/es.json"),
        "it" => include_str!("../../src/i18n/lang/it.json"),
        "nl" => include_str!("../../src/i18n/lang/nl.json"),
        "pl" => include_str!("../../src/i18n/lang/pl.json"),
        _ => include_str!("../../src/i18n/lang/en.json"),
    }
}

pub(crate) fn parse(lang: &str) -> Map<String, Value> {
    match serde_json::from_str::<Value>(file(lang)) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Sprache aus der Umgebung (LANG, LC_ALL …), sonst Englisch
pub fn system_lang() -> String {
    for k in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(k) {
            let l = v.get(..2).unwrap_or("").to_ascii_lowercase();
            if LANGS.iter().any(|(c, _)| *c == l) {
                return l;
            }
        }
    }
    "en".into()
}

pub struct Texts {
    pub lang: String,
    map: Map<String, Value>,
    en: Map<String, Value>,
}

impl Texts {
    pub fn new(lang: &str) -> Self {
        // eigenes Sprachpaket (langpack.rs), seine Texte sind schon bereinigt
        if let Some(map) = crate::langpack::get(lang) {
            return Texts { lang: lang.into(), map, en: parse("en") };
        }
        let lang = if LANGS.iter().any(|(c, _)| *c == lang) { lang } else { "en" };
        Texts { lang: lang.into(), map: parse(lang), en: if lang == "en" { Map::new() } else { parse("en") } }
    }

    /// ohne Texte (kurz ausgeliehen, z. B. während ein Fenster `self` braucht)
    pub fn empty() -> Self {
        Texts { lang: String::new(), map: Map::new(), en: Map::new() }
    }

    /// gibt es den Schlüssel (in der Sprache oder auf Englisch)?
    pub fn has_key(&self, key: &str) -> bool {
        self.map.contains_key(key) || self.en.contains_key(key)
    }

    /// Text zum Schlüssel (fehlt er: Englisch, sonst der Schlüssel selbst – wie t() in der App)
    pub fn t(&self, key: &str) -> String {
        let raw = self.map.get(key).or_else(|| self.en.get(key)).and_then(|v| v.as_str()).unwrap_or(key);
        plain(raw)
    }
    /// Text wie gespeichert (ohne `plain`), fehlt er: Englisch, sonst der Schlüssel – für G-Code-Kommentare und Aufträge
    /// an die Rechnung, die den Text der App genau so brauchen (t/tMm in src/i18n/i18n.ts)
    pub fn raw(&self, key: &str) -> String {
        self.map.get(key).or_else(|| self.en.get(key)).and_then(|v| v.as_str()).unwrap_or(key).to_string()
    }
    /// alle Schlüssel der englischen Datei, in ihrer Reihenfolge (Object.keys(en) in der App)
    pub fn en_keys(&self) -> Vec<&str> {
        let en = if self.en.is_empty() { &self.map } else { &self.en };
        en.keys().map(String::as_str).collect()
    }
    /// gibt es den Schlüssel in dieser Sprache selbst (ohne Englisch als Ersatz)?
    #[cfg(test)]
    pub fn has(&self, key: &str) -> bool {
        self.map.get(key).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty())
    }
    /// mit Platzhaltern
    pub fn tv(&self, key: &str, vars: &[(&str, String)]) -> String {
        // Zoll gewählt: "{w} × {h} mm" samt Einheit umstellen (wie t() der App, unittpl.rs); in mm passiert nichts
        let mut s = crate::unittpl::unit_template(&self.t(key), vars, crate::unitfld::inch());
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

/// `<br>` wird Zeilenumbruch, `<b>`/`</b>` fallen weg (mehr erlaubt safeText in der App nicht)
pub fn plain(s: &str) -> String {
    s.replace("<br>", "\n").replace("<br/>", "\n").replace("<b>", "").replace("</b>", "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_texts_of_the_trial_piece() {
        for (l, _) in LANGS {
            let m = parse(l);
            assert!(m.len() > 1000, "{l}");
            for k in crate::KEYS {
                assert!(m.get(*k).and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()), "{l}: {k}");
            }
        }
    }

    #[test]
    fn placeholders_and_marks() {
        let t = Texts::new("de");
        assert_eq!(t.tv("gear.placed", &[("what", "Stirnrad".into()), ("n", "2".into())]), "Stirnrad eingefügt (2 Teile)");
        assert_eq!(plain("a<br>b <b>c</b>"), "a\nb c");
        assert_eq!(Texts::new("xx").lang, "en");
    }
}
