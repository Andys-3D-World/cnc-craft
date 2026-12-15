//! EIGENE ÄNDERUNGEN DES PROBESTÜCKS – neben der App, nie in ihrer Datei.
//!
//! Die Bibliothek und die Seite „Einrichten“ zeigen die Werte der App (settings.json, nur gelesen, settings.rs). Was man
//! im Probestück ändert, landet hier: `trial-settings.json` im Datenordner des Probestücks (neben `gpu.json`), Aufbau
//! `{format: "cnc-craft-native-overrides", version: 1, data: {Schlüssel: Text}}` – dieselben Schlüssel und Texte wie im
//! localStorage der App (`cnc_craft_tool_library` …). Beim Lesen der Einstellungen liegen diese Werte über denen der App
//! (Settings::load); „Werte der App übernehmen“ löscht sie wieder. Die settings.json der App wird nie geschrieben.
//! Zum Ausprobieren eine andere Datei: Umgebungsvariable `CNC_CRAFT_NATIVE_STORE=/pfad/datei.json`.
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

const FORMAT: &str = "cnc-craft-native-overrides";
const FILE: &str = "trial-settings.json";
/// wie settings.rs: größer wird die Datei nie
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// zählt jedes Schreiben (projlib.rs liest die Bibliothek danach neu)
static REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Nummer des letzten Schreibens in diesem Programmlauf
pub fn rev() -> u64 {
    REV.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    data: BTreeMap<String, String>,
    path: Option<PathBuf>,
}

/// Datei des Probestücks (oder CNC_CRAFT_NATIVE_STORE)
pub fn path() -> Option<PathBuf> {
    // Tests mit dem ganzen Programm (slots.rs) schreiben nie in die echte Datei
    #[cfg(test)]
    if std::env::var_os("CNC_CRAFT_NATIVE_STORE").is_none() {
        return Some(std::env::temp_dir().join(format!("cnc-native-tests-{}", std::process::id())).join(FILE));
    }
    std::env::var_os("CNC_CRAFT_NATIVE_STORE").map(PathBuf::from).or_else(|| eframe::storage_dir(crate::gpu::APP_ID).map(|d| d.join(FILE)))
}

impl Store {
    pub fn load() -> Self {
        static LAST: std::sync::Mutex<Option<(crate::settings::Stamp, Store)>> = std::sync::Mutex::new(None);
        let Some(p) = path() else { return Store::default() };
        // unverändert seit dem letzten Mal: nicht noch einmal auswerten (settings.rs)
        let key = crate::settings::stamp(Some(&p));
        if let Some((k, s)) = LAST.lock().ok().as_deref().and_then(Option::as_ref) {
            if *k == key {
                return s.clone();
            }
        }
        let s = Self::read(p);
        if let Ok(mut m) = LAST.lock() {
            *m = Some((key, s.clone()));
        }
        s
    }

    /// Fehlt die Datei oder ist sie kaputt: leer (dann gelten die Werte der App)
    pub fn read(path: PathBuf) -> Self {
        let data = std::fs::metadata(&path)
            .ok()
            .filter(|m| m.len() <= MAX_BYTES)
            .and_then(|_| std::fs::read_to_string(&path).ok())
            .and_then(|t| Self::parse(&t))
            .unwrap_or_default();
        Store { data, path: Some(path) }
    }

    fn parse(text: &str) -> Option<BTreeMap<String, String>> {
        let v: Value = serde_json::from_str(text).ok()?;
        if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
            return None;
        }
        let d = v.get("data")?.as_object()?;
        Some(d.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect())
    }

    pub fn to_text(&self) -> String {
        let data: Map<String, Value> = self.data.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
        format!("{}\n", serde_json::to_string_pretty(&json!({ "format": FORMAT, "version": 1, "data": data })).unwrap_or_default())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.data.get(key).map(String::as_str)
    }
    pub fn set(&mut self, key: &str, value: String) {
        self.data.insert(key.to_string(), value);
    }
    pub fn remove(&mut self, key: &str) {
        self.data.remove(key);
    }
    pub fn has(&self, key: &str) -> bool {
        self.data.contains_key(key)
    }
    pub fn entries(&self) -> impl Iterator<Item = (&String, &String)> {
        self.data.iter()
    }

    /// Schreiben (erst eine Nebendatei, dann umbenennen – ein Absturz lässt nie eine halbe Datei zurück)
    pub fn save(&self) -> Result<(), String> {
        let p = self.path.clone().ok_or("no folder for settings")?;
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let tmp = p.with_extension("json.tmp");
        std::fs::write(&tmp, self.to_text()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        crate::settings::changed();
        Ok(())
    }

    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Store { data: BTreeMap::new(), path: Some(path) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_only_its_own_file_and_reads_it_back() {
        let dir = std::env::temp_dir().join(format!("cnc-native-store-{}", std::process::id()));
        let p = dir.join(FILE);
        let _ = std::fs::remove_file(&p);
        let mut s = Store::read(p.clone());
        assert_eq!(s.get("cnc_craft_tool_library"), None);
        s.set("cnc_craft_tool_library", "[]".into());
        s.set("cnc_craft_active_tool_id", "t2".into());
        s.save().unwrap();
        let back = Store::read(p.clone());
        assert_eq!(back.get("cnc_craft_active_tool_id"), Some("t2"));
        assert_eq!(back.get("cnc_craft_tool_library"), Some("[]"));
        assert!(std::fs::read_to_string(&p).unwrap().contains(FORMAT));
        assert!(!p.with_extension("json.tmp").exists());
        // fremde oder kaputte Datei: leer
        std::fs::write(&p, r#"{"format":"cnc-craft-settings","data":{"a":"b"}}"#).unwrap();
        assert_eq!(Store::read(p.clone()).get("a"), None);
        std::fs::write(&p, "{").unwrap();
        assert_eq!(Store::read(p.clone()).entries().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
