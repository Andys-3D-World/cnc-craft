//! TEXTE: dieselben Sprachdateien wie die App (src/i18n/lang/*.json, gleiche Schlüssel). Platzhalter `{name}` wie dort;
//! die erlaubten Auszeichnungen (`<b>`, `<br>`) werden zu einfachem Text.
use serde_json::{Map, Value};
use std::sync::Arc;

pub const LANGS: [(&str, &str); 11] = [
    ("de", "Deutsch"),
    ("en", "English"),
    ("zh", "简体中文"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português (Brasil)"),
    ("cs", "Čeština"),
    ("tr", "Türkçe"),
];

/// Wort in Großbuchstaben: im Türkischen wird aus i ein İ und aus ı ein I
pub fn upper(lang: &str, s: &str) -> String {
    if lang == "tr" { s.replace('i', "İ").to_uppercase() } else { s.to_uppercase() }
}

fn file(lang: &str) -> &'static str {
    match lang {
        "de" => include_str!("../../src/i18n/lang/de.json"),
        "fr" => include_str!("../../src/i18n/lang/fr.json"),
        "es" => include_str!("../../src/i18n/lang/es.json"),
        "it" => include_str!("../../src/i18n/lang/it.json"),
        "nl" => include_str!("../../src/i18n/lang/nl.json"),
        "pl" => include_str!("../../src/i18n/lang/pl.json"),
        "zh" => include_str!("../../src/i18n/lang/zh.json"),
        "pt" => include_str!("../../src/i18n/lang/pt.json"),
        "cs" => include_str!("../../src/i18n/lang/cs.json"),
        "tr" => include_str!("../../src/i18n/lang/tr.json"),
        _ => include_str!("../../src/i18n/lang/en.json"),
    }
}

pub(crate) fn parse(lang: &str) -> Map<String, Value> {
    match serde_json::from_str::<Value>(file(lang)) {
        Ok(Value::Object(m)) => m,
        _ => Map::new(),
    }
}

/// Nur die Einträge, deren Schlüssel `want` will: überfliegt die Datei Zeile für Zeile (je Zeile ein Eintrag), das geht viel
/// schneller, als alles zu lesen
fn pick(text: &str, want: &dyn Fn(&str) -> bool) -> Map<String, Value> {
    let mut out = Map::new();
    for l in text.lines().map(str::trim) {
        let Some(key) = l.strip_prefix('"').and_then(|r| r.split('"').next()).filter(|k| want(k)) else { continue };
        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(&format!("{{{}}}", l.strip_suffix(',').unwrap_or(l))) {
            out.extend(m);
        } else {
            debug_assert!(false, "{key}");
        }
    }
    out
}

/// Text eines Schlüssels in jeder eingebauten Sprache, wie gespeichert (damit erkennt das Programm Kommentare in G-Code aus
/// einer anderen Sprache); jede Datei wird je Schlüssel nur einmal überflogen
pub fn everywhere(key: &str) -> Vec<String> {
    static DONE: std::sync::Mutex<Vec<(String, Vec<String>)>> = std::sync::Mutex::new(Vec::new());
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = done.iter().find(|(k, _)| k == key) {
        return v.clone();
    }
    let v: Vec<String> = LANGS.iter().filter_map(|(l, _)| Some(pick(file(l), &|k| k == key).get(key)?.as_str()?.to_string())).collect();
    done.push((key.into(), v.clone()));
    v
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

/// eine Kopie kostet nichts: die Texte selbst gibt es nur einmal
#[derive(Clone)]
pub struct Texts {
    pub lang: String,
    map: Arc<Map<String, Value>>,
    en: Arc<Map<String, Value>>,
}

impl Texts {
    pub fn new(lang: &str) -> Self {
        // eigenes Sprachpaket (langpack.rs), seine Texte sind schon bereinigt
        if let Some(map) = crate::langpack::get(lang) {
            return Texts { lang: lang.into(), map: map.into(), en: parse("en").into() };
        }
        let lang = if LANGS.iter().any(|(c, _)| *c == lang) { lang } else { "en" };
        Texts { lang: lang.into(), map: parse(lang).into(), en: if lang == "en" { Map::new() } else { parse("en") }.into() }
    }

    /// nur ein Teil der Texte einer eingebauten Sprache (shipnames.rs)
    pub(crate) fn some(lang: &str, want: &dyn Fn(&str) -> bool) -> Self {
        Texts { lang: lang.into(), map: pick(file(lang), want).into(), en: Arc::default() }
    }
    /// dasselbe für ein eigenes Sprachpaket; was ihm fehlt, kommt aus `en`
    pub(crate) fn some_of_pack(code: &str, want: &dyn Fn(&str) -> bool, en: &Texts) -> Option<Self> {
        let map: Map<String, Value> = crate::langpack::get(code)?.into_iter().filter(|(k, _)| want(k)).collect();
        Some(Texts { lang: code.into(), map: map.into(), en: en.map.clone() })
    }

    /// ohne Texte (kurz ausgeliehen, z. B. während ein Fenster `self` braucht)
    pub fn empty() -> Self {
        Texts { lang: String::new(), map: Arc::default(), en: Arc::default() }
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
    /// Quelle für G-Code-Kommentare: bei Chinesisch die englischen Texte, sonst wie `raw`.
    /// G-Code-Kommentare werden nicht übersetzt und müssen für die Steuerung lesbar bleiben.
    fn gcode_map(&self) -> &Map<String, Value> {
        if self.lang == "zh" && !self.en.is_empty() { &self.en } else { &self.map }
    }
    /// G-Code-Kommentar ohne `plain` (für `jobtext::ascii`); bei Chinesisch auf Englisch
    pub fn gc_raw(&self, key: &str) -> String {
        self.gcode_map().get(key).or_else(|| self.en.get(key)).and_then(|v| v.as_str()).unwrap_or(key).to_string()
    }
    /// G-Code-Kommentar als einfacher Text; bei Chinesisch auf Englisch
    pub fn gc(&self, key: &str) -> String {
        plain(&self.gc_raw(key))
    }
    /// G-Code-Kommentar mit Platzhaltern; bei Chinesisch auf Englisch
    pub fn gc_tv(&self, key: &str, vars: &[(&str, String)]) -> String {
        let mut s = crate::unittpl::unit_template(&self.gc(key), vars, crate::unitfld::inch());
        for (k, v) in vars {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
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

    /// jeder fest hingeschriebene Schlüssel (`t("…")`, `tv("…"`, `raw("…"`) hat einen Text – sonst stünde der Schlüssel im Fenster
    #[test]
    fn every_key_in_the_code_has_a_text() {
        fn files(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()) {
                if e.is_dir() {
                    files(&e, out);
                } else if e.extension().is_some_and(|x| x == "rs") {
                    out.push(e);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut all = vec![];
        files(&root.join("src"), &mut all);
        files(&root.join("../core/src"), &mut all);
        let en = parse("en");
        let (mut seen, mut missing) = (0, std::collections::BTreeSet::new());
        for f in all {
            let text = std::fs::read_to_string(&f).unwrap();
            for call in ["t(\"", "tv(\"", "raw(\""] {
                for (at, _) in text.match_indices(call) {
                    // nur der Aufruf selbst: davor steht „.“ (tx.t) oder kein Buchstabe
                    let before = text[..at].chars().next_back().unwrap_or(' ');
                    let key = text[at + call.len()..].split('"').next().unwrap_or("");
                    let looks = key.split('.').count() > 1 && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_') && key.starts_with(|c: char| c.is_ascii_lowercase()) && !key.ends_with('.');
                    if before == '.' && looks {
                        seen += 1;
                        if !en.contains_key(key) {
                            missing.insert(format!("{}: {key}", f.file_name().unwrap().to_string_lossy()));
                        }
                    }
                }
            }
        }
        assert!(seen > 3000, "{seen}");
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn placeholders_and_marks() {
        let t = Texts::new("de");
        assert_eq!(t.tv("gear.placed", &[("what", "Stirnrad".into()), ("n", "2".into())]), "Stirnrad eingefügt (2 Teile)");
        assert_eq!(plain("a<br>b <b>c</b>"), "a\nb c");
        assert_eq!(Texts::new("xx").lang, "en");
    }

    #[test]
    fn gcode_comments_stay_english_in_chinese() {
        let zh = Texts::new("zh");
        assert_eq!(zh.gc_raw("gc.unitMm"), "units mm");
        assert_eq!(zh.gc("gc.tool"), "tool: {name}, diameter {d} mm");
        assert_eq!(zh.gc_tv("gc.tool", &[("name", "6 mm".into()), ("d", "6".into())]), "tool: 6 mm, diameter 6 mm");
        // Die Oberfläche selbst bleibt chinesisch.
        assert_eq!(zh.t("gc.unitMm"), "单位：mm");
        let de = Texts::new("de");
        assert_eq!(de.gc("gc.unitMm"), de.t("gc.unitMm"));
    }
}
