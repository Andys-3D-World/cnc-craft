/**
 * SMARTE WERKSTATT (Reiter "Maschine"): Absaugung, Kompressor … mit dem Job ein- und ausschalten
 *
 * Geräte an smarten Steckdosen (Shelly, Tasmota, Home Assistant …) per HTTP oder MQTT.
 * Job startet → „Ein“, Job endet (fertig/abgebrochen/getrennt) → nach dem Nachlauf „Aus“.
 * Das Schalten selbst macht Rust (workshop.rs) in eigenen Threads – Fehler stören den Job nie,
 * sie erscheinen nur in der Konsole. Passwörter/Schlüssel stehen nie in der Konsole.
 * Gespeichert unter cnc_craft_workshop_devices (wird über settingsStore.ts mitgesichert).
 * Ablauf (Laden, Speichern, Eingaben, Test-Knöpfe, Meldungen): src-ui/workh.rs, Liste: src-ui/wsw.rs.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { panelHtml } from "./panelTpl";

interface WorkshopDevice {
  kind: "http" | "mqtt";
  method: string;
  onUrl: string; offUrl: string;
  host: string; port: number;
  topic: string; onPayload: string; offPayload: string;
}

/** Vorlagen: füllen die Felder vor („IP“ durch die Adresse der Steckdose ersetzen) */
const PRESETS: Record<string, Partial<WorkshopDevice>> = {
  shelly1: { kind: "http", method: "GET", onUrl: "http://IP/relay/0?turn=on", offUrl: "http://IP/relay/0?turn=off" },
  shelly2: { kind: "http", method: "GET", onUrl: "http://IP/rpc/Switch.Set?id=0&on=true", offUrl: "http://IP/rpc/Switch.Set?id=0&on=false" },
  tasmota: { kind: "http", method: "GET", onUrl: "http://IP/cm?cmnd=Power%20On", offUrl: "http://IP/cm?cmnd=Power%20Off" },
  tasmotaMqtt: { kind: "mqtt", host: "IP", port: 1883, topic: "cmnd/tasmota/POWER", onPayload: "ON", offPayload: "OFF" },
  haWebhook: { kind: "http", method: "POST", onUrl: "http://homeassistant.local:8123/api/webhook/cnc_on", offUrl: "http://homeassistant.local:8123/api/webhook/cnc_off" },
  http: { kind: "http", method: "GET" },
  mqtt: { kind: "mqtt", port: 1883 },
};

// HTML aus Rust (src-wasm/panels.rs); die Vorlagen-Liste dort muss PRESETS entsprechen (tests/panelTplRust.test.ts)
export function workshopPanelHtml(): string {
  return panelHtml("workshopPanel", t);
}

export function initWorkshopPanel(appendToConsole: (s: string) => void) {
  void loadRustUi().then(ui => ui?.workshop_init({ t, keysWithPrefix, PRESETS, invoke, listen }, appendToConsole));
}
