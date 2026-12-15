//! UPDATE AUS DER APP HERAUS (tauri-plugin-updater)
//!
//! Die Oberfläche sucht das passende Release selbst (update/updater.ts, auch Beta-Versionen) und
//! gibt hier die Adresse der Datei latest.json aus diesem Release weiter. Das Plugin lädt das Update,
//! prüft die Unterschrift (öffentlicher Schlüssel in tauri.conf.json → plugins.updater.pubkey) und
//! installiert es:
//!   - macOS: ersetzt CNC Craft.app (ohne „aus dem Internet“-Markierung → kein „Trotzdem öffnen“)
//!   - Windows: startet das Setup ohne Rückfragen und beendet die App
//!   - Linux: ersetzt die .AppImage – vorher bleibt die bisherige Version als Kopie daneben liegen
//!     („CNC.Craft_<alte Version>_previous.AppImage“), damit man zur funktionierenden Version zurück kann.
//!     Es bleibt nur die letzte Kopie, ältere eigene Kopien werden nach dem Update entfernt.
//!
//! Danach startet update_restart die App neu.

use serde::Serialize;
use crate::updatefiles::{keep_copy, remove_older_copies};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

/// Ergebnis für die Oberfläche: installierte Version (leer = nichts Neueres) und Name der Kopie (leer = keine)
#[derive(Serialize)]
pub struct Installed {
    version: String,
    kept: String,
}

/// Nur Dateien aus den Releases des eigenen Repositorys (die Unterschrift wird zusätzlich geprüft)
const RELEASE_PREFIX: &str = "https://github.com/Andys-3D-World/cnc-craft/releases/download/";

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: Option<u64>,
}

/// Prüft die Adresse erst NACH dem Zerlegen: „%2e%2e“ wird dabei zu „..“ aufgelöst und darf nicht aus den Releases führen
fn manifest_url(manifest: &str) -> Option<tauri::Url> {
    if !manifest.starts_with(RELEASE_PREFIX) || manifest.contains("..") || manifest.contains('%') {
        return None;
    }
    let url = tauri::Url::parse(manifest).ok()?;
    let ok = url.as_str().starts_with(RELEASE_PREFIX)
        && url.path().ends_with("/latest.json")
        && url.query().is_none()
        && url.fragment().is_none();
    ok.then_some(url)
}

/// Pfad der laufenden .AppImage (wie beim Updater-Plugin aus `APPIMAGE`). `None`: keine AppImage
/// (.deb/.rpm, macOS, Windows) – dann gibt es keine Kopie.
#[cfg(target_os = "linux")]
fn running_appimage(app: &AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.env().appimage.map(PathBuf::from)
}

#[cfg(not(target_os = "linux"))]
fn running_appimage(_app: &AppHandle) -> Option<PathBuf> {
    None
}

/// Kopie der laufenden AppImage anlegen. Rückgabe: (Kopie, laufende Datei), `None` = keine Kopie nötig
fn keep_running_appimage(app: &AppHandle) -> Result<Option<(PathBuf, PathBuf)>, String> {
    let Some(running) = running_appimage(app) else { return Ok(None) };
    let old = app.package_info().version.to_string();
    let kept = keep_copy(&running, &old).map_err(|e| format!("keep-copy: {e}"))?;
    Ok(kept.map(|k| (k, running)))
}

/// Lädt und installiert das Update aus `manifest` (…/latest.json). Bei einer AppImage bleibt die
/// bisherige Version als Kopie daneben. Klappt die Kopie nicht, wird nichts installiert.
#[tauri::command]
pub async fn update_install(app: AppHandle, manifest: String) -> Result<Installed, String> {
    let url = manifest_url(&manifest).ok_or_else(|| "bad-url".to_string())?;
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|e| e.to_string())?
        .build()
        .map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok(Installed { version: String::new(), kept: String::new() });
    };
    let version = update.version.clone();
    let h = app.clone();
    let mut done = 0u64;
    let bytes = update
        .download(
            move |chunk, total| {
                done += chunk as u64;
                let _ = h.emit("update-progress", Progress { done, total });
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    // erst nach dem Download sichern: ein abgebrochener Download lässt alles wie es war
    let kept = keep_running_appimage(&app)?;
    if let Err(e) = update.install(&bytes) {
        // nichts installiert (das Plugin stellt die alte Datei wieder her) → die frische Kopie ist überflüssig.
        // Fehlt die laufende Datei trotzdem, bleibt die Kopie – sie ist dann die einzige funktionierende Version.
        if let Some((k, running)) = &kept {
            if running.is_file() {
                let _ = std::fs::remove_file(k);
            }
        }
        return Err(e.to_string());
    }
    let mut kept_name = String::new();
    if let Some((k, running)) = &kept {
        if let Some(dir) = k.parent() {
            remove_older_copies(dir, k, running);
        }
        kept_name = k.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    }
    Ok(Installed { version, kept: kept_name })
}

/// Neu starten nach dem Update – vorher laufende Jobs aller Maschinen sicher anhalten
#[tauri::command]
pub fn update_restart(app: AppHandle) {
    crate::close_all();
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_only_from_own_releases() {
        let ok = "https://github.com/Andys-3D-World/cnc-craft/releases/download/v0.4.3/latest.json";
        assert!(manifest_url(ok).is_some());
        assert!(manifest_url("https://github.com/Andys-3D-World/cnc-craft/releases/download/v1/../../../other/latest.json").is_none());
        assert!(manifest_url("https://github.com/Andys-3D-World/cnc-craft/releases/download/%2e%2e/%2e%2e/x/latest.json").is_none());
        assert!(manifest_url("https://github.com/Andys-3D-World/cnc-craft/releases/download/v1/latest.json?x=1").is_none());
        assert!(manifest_url("https://evil.example/Andys-3D-World/cnc-craft/releases/download/v1/latest.json").is_none());
        assert!(manifest_url("https://github.com/Andys-3D-World/cnc-craft/releases/download/v1/other.json").is_none());
    }
}
