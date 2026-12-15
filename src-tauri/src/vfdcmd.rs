//! Tauri-Befehle für den Frequenzumrichter (vfd.rs). Nur dünne Hüllen: die Arbeit macht vfd.rs, das auch das
//! Probestück (native/) ohne Tauri einbindet. Namen und Argumente der Befehle wie bisher (src-ui/vfdw.rs ruft sie).
use crate::vfd::{self, VfdProfile, VfdStatus};
use std::time::Duration;

#[tauri::command]
pub async fn vfd_profiles() -> Vec<VfdProfile> { vfd::builtin_profiles() }

/// target = "tcp://host[:port]" (Modbus TCP, Standard-Port 502) oder serieller Port (RTU).
/// profile = Kennung eines eingebauten Profils; custom = eigenes Profil (hat Vorrang)
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn vfd_connect(
    target: String, baud: u32, parity: String, unit: u8, profile: String, custom: Option<VfdProfile>,
    max_rpm: f64, max_hz: f64,
) -> Result<VfdStatus, String> {
    vfd::connect(target, baud, parity, unit, profile, custom, max_rpm, max_hz).await
}

/// Trennen – vorher Stopp senden
#[tauri::command]
pub async fn vfd_disconnect() -> Result<(), String> { vfd::disconnect().await }

#[tauri::command]
pub async fn vfd_set_speed(rpm: f64) -> Result<(), String> { vfd::set_speed(rpm).await }

/// direction = "fwd", "rev" oder "stop"
#[tauri::command]
pub async fn vfd_set_direction(direction: String) -> Result<(), String> { vfd::set_direction(&direction).await }

#[tauri::command]
pub async fn vfd_status() -> Result<VfdStatus, String> { vfd::status().await }

/// Programm wird geschlossen: Spindel anhalten (höchstens ~2 s warten)
pub fn stop_blocking() {
    tauri::async_runtime::block_on(vfd::stop_within(Duration::from_secs(2)));
}
