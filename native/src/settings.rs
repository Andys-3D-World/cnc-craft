//! EINSTELLUNGEN DER NORMALEN APP – nur lesen, nie schreiben.
//!
//! Die App spiegelt ihren localStorage in eine Datei (src-tauri/src/store.rs): `settings.json` im App-Datenordner
//! (Kennung `com.andys3dworld.cnc-craft`), Aufbau `{format, version, saved, data: {Schlüssel: Text}}`. Werkzeuge,
//! Laser-Ebenen, Plasma-Schnitte, Arc Fitting … liegen dort unter denselben Schlüsseln wie im localStorage
//! (`cnc_craft_tool_library` …). Fehlt die Datei, gelten die Werte ab Werk (wie bei einer frischen App).
//! Zum Ausprobieren eine andere Datei: Umgebungsvariable `CNC_CRAFT_SETTINGS=/pfad/settings.json`.
//! Änderungen, die man im Probestück macht (Bibliothek, Einrichten), liegen in dessen eigener Datei (natstore.rs) und
//! gelten über den Werten der App (`load`); `load_app` liest nur die App.
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

/// Kennung der App (tauri.conf.json → identifier): Name des Datenordners
const APP_ID: &str = "com.andys3dworld.cnc-craft";
const FILE: &str = "settings.json";
/// wie store.rs: größer wird eine Einstellungsdatei nie
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Wie die Datei gelesen wurde (für den Hinweis im Auftrag-Reiter)
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// gelesen
    Read(PathBuf),
    /// keine Datei da: Werte ab Werk
    Missing(Option<PathBuf>),
    /// da, aber nicht lesbar: Werte ab Werk
    Broken(PathBuf, String),
}

/// Felder der Seite, die die App nicht speichert, sondern beim Rechnen aus dem Fenster liest (cam.ts: `dim-depth`,
/// `dim-pocket-strategy`): gelten nur, solange das Probestück läuft, und liegen beim Laden über allem (rpanel.rs setzt sie)
static SESSION: std::sync::Mutex<std::collections::BTreeMap<String, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Wert eines Felds der Seite für diese Sitzung merken (nie gespeichert)
pub fn set_session(key: &str, value: String) {
    if let Ok(mut m) = SESSION.lock() {
        m.insert(key.to_string(), value);
    }
}

#[derive(Clone)]
pub struct Settings {
    data: HashMap<String, String>,
    pub source: Source,
}

/// Datenordner der App wie bei Tauri (app_data_dir): macOS Application Support, Windows %APPDATA%,
/// Linux $XDG_DATA_HOME oder ~/.local/share
pub fn app_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| home.map(|h| h.join(".local").join("share")))
    };
    base.map(|b| b.join(APP_ID))
}

impl Settings {
    /// Werte der App mit den Änderungen des Probestücks darüber (natstore.rs)
    pub fn load() -> Self {
        let mut s = Self::load_app();
        s.overlay(&crate::natstore::Store::load());
        for (k, v) in SESSION.lock().map(|m| m.clone()).unwrap_or_default() {
            s.data.insert(k, v);
        }
        s
    }

    /// Eigene Werte des Probestücks über die der App legen (gleiche Schlüssel)
    pub fn overlay(&mut self, own: &crate::natstore::Store) {
        for (k, v) in own.entries() {
            self.data.insert(k.clone(), v.clone());
        }
    }

    /// Nur die Datei der App (oder CNC_CRAFT_SETTINGS); ohne Datei: Werte ab Werk
    pub fn load_app() -> Self {
        let path = std::env::var_os("CNC_CRAFT_SETTINGS").map(PathBuf::from).or_else(|| app_dir().map(|d| d.join(FILE)));
        match path {
            Some(p) => Self::read(p),
            None => Settings { data: HashMap::new(), source: Source::Missing(None) },
        }
    }

    pub fn read(path: PathBuf) -> Self {
        let empty = |source| Settings { data: HashMap::new(), source };
        match std::fs::metadata(&path) {
            Err(_) => return empty(Source::Missing(Some(path))),
            Ok(m) if m.len() > MAX_BYTES => return empty(Source::Broken(path, "too large".into())),
            Ok(_) => {}
        }
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Self::parse(&t)) {
            Ok(data) => Settings { data, source: Source::Read(path) },
            Err(e) => empty(Source::Broken(path, e)),
        }
    }

    /// Inhalt einer settings.json: nur Texte unter `data` zählen (so liest sie die App, settingsStore.ts)
    fn parse(text: &str) -> Result<HashMap<String, String>, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if v.get("format").and_then(|f| f.as_str()) != Some("cnc-craft-settings") {
            return Err("not a CNC Craft settings file".into());
        }
        let data = v.get("data").and_then(|d| d.as_object()).ok_or("no data")?;
        Ok(data.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
    }

    /// Feste Werte (Tests, Zwillings-Vergleich)
    #[cfg(test)]
    pub fn from_map(data: HashMap<String, String>) -> Self {
        Settings { data, source: Source::Missing(None) }
    }

    /// localStorage.setItem(key, value) – nur für diese Rechnung (wird nicht gespeichert)
    pub fn set(&mut self, key: &str, value: String) {
        self.data.insert(key.to_string(), value);
    }

    /// localStorage.getItem(key)
    pub fn get(&self, key: &str) -> Option<String> {
        self.data.get(key).cloned()
    }

    /// Alle Einträge als ein Text, sortiert – ändert sich einer, ist er ein anderer (jobstale.rs)
    pub fn fingerprint(&self, skip: &[&str]) -> String {
        let mut l: Vec<String> = self.data.iter().filter(|(k, _)| !skip.contains(&k.as_str())).map(|(k, v)| format!("{k}={v}")).collect();
        l.sort_unstable();
        l.join("\n")
    }

    /// JSON.parse(localStorage.getItem(key)) – None, wenn der Schlüssel fehlt oder kein JSON ist
    pub fn json(&self, key: &str) -> Option<Value> {
        self.data.get(key).and_then(|s| serde_json::from_str(s).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cnc-native-settings-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(FILE);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn reads_the_mirror_of_the_app_and_never_needs_it() {
        let p = tmp("ok", r#"{"format":"cnc-craft-settings","version":1,"saved":"x","data":{"cnc_craft_arc_fit":"{\"on\":true}","n":5}}"#);
        let s = Settings::read(p.clone());
        assert_eq!(s.source, Source::Read(p.clone()));
        assert_eq!(s.get("cnc_craft_arc_fit").as_deref(), Some(r#"{"on":true}"#));
        assert_eq!(s.json("cnc_craft_arc_fit").unwrap()["on"], true);
        // nur Texte, wie localStorage
        assert_eq!(s.get("n"), None);
        // nur gelesen: die Datei bleibt, wie sie war
        assert!(std::fs::read_to_string(&p).unwrap().contains("\"n\":5"));
        let missing = Settings::read(p.with_file_name("nothing.json"));
        assert!(matches!(missing.source, Source::Missing(Some(_))));
        assert_eq!(missing.get("cnc_craft_arc_fit"), None);
        let broken = Settings::read(tmp("broken", "{"));
        assert!(matches!(broken.source, Source::Broken(..)));
        let other = Settings::read(tmp("other", r#"{"format":"x","data":{"a":"b"}}"#));
        assert!(matches!(other.source, Source::Broken(..)) && other.get("a").is_none());
    }

    #[test]
    fn own_values_of_the_trial_piece_lie_over_the_app() {
        let p = tmp("overlay", r#"{"format":"cnc-craft-settings","version":1,"saved":"x","data":{"a":"app","b":"app"}}"#);
        let mut s = Settings::read(p.clone());
        let mut own = crate::natstore::Store::at(p.with_file_name("own.json"));
        own.set("b", "own".into());
        own.set("c", "own".into());
        s.overlay(&own);
        assert_eq!((s.get("a").as_deref(), s.get("b").as_deref(), s.get("c").as_deref()), (Some("app"), Some("own"), Some("own")));
        // die Datei der App bleibt, wie sie war
        assert!(std::fs::read_to_string(&p).unwrap().contains(r#""b":"app""#));
    }

    #[test]
    fn app_folder_has_the_app_id() {
        if let Some(d) = app_dir() {
            assert!(d.ends_with(APP_ID), "{d:?}");
        }
    }
}
