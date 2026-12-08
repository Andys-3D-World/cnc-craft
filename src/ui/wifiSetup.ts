/**
 * WLAN EINRICHTEN (Reiter „Maschine“ → Verbindung → 📶 WLAN einrichten)
 *
 * Heimnetz-Name und Passwort (oder eigenes WLAN des Boards) sicher ans Board schicken –
 * auch mit Sonderzeichen, die GRBL sonst unterwegs „verschluckt“ (! ? ~, Umlaute, ( ) ;).
 * Welche Zeichen wo Probleme machen und wie sie umgangen werden: wifiCodec.ts.
 *
 * Die Zeile mit dem Passwort wird nie ins Protokoll/die Konsole geschrieben.
 * 📡 Suchen: das Board selbst sucht WLANs in der Nähe ([ESP410]) – Name anklicken statt abtippen.
 */
import { invoke } from "@tauri-apps/api/core";
import { t } from "../i18n/i18n";
import { machine, sendAndWait, MACHINE_EVENT } from "../machine";
import { analyze, planWifi, WifiFw, parseApList, signalBars, hostSlug, isDefaultHost, hostLine } from "../wifiCodec";
import { loadRustUi } from "../rustUi";

// Fenster, Board-Abfragen ($I, [ESP410], $70 …), Senden und Prüfen laufen in Rust (src-ui/wifih.rs).
// Hier bleiben nur die zwei Abfragen, die auch connection.ts braucht.

/** Welche Firmware-Familie hängt dran? */
export function wifiFirmware(): WifiFw {
  if (!machine.connected || machine.protocol !== "grbl") return "none";
  if (machine.firmware === "FluidNC") return "fluidnc";
  if (machine.firmware === "grblHAL") return "grblhal";
  if (machine.firmware === "Grbl_ESP32" || /MKS|DLC32|ESP32/i.test(machine.info.name + " " + machine.info.fw + " " + machine.info.raw.join(" "))) return "esp32";
  // Netzwerk-Verbindung = hat sicher WLAN; Rest (Arduino-GRBL) hat keins
  if (machine.port.startsWith("tcp://")) return "esp32";
  return "none";
}

/**
 * MKS DLC32 MAX (und neuere MKS-Firmware): WLAN steht in $50–$54 statt [ESP100]/[ESP101].
 * Erkennbar an $53 in den Einstellungen oder am Namen „DLC32 MAX“.
 */
export function isMksWifi(): boolean {
  return machine.settings.has("$53") || /DLC32\s*MAX/i.test(`${machine.info.name} ${machine.info.fw}`);
}

/** 📶 WLAN einrichten: Fenster und Ablauf in Rust */
export function openWifiSetup(log: (s: string) => void) {
  const H = { t, machine, sendAndWait, MACHINE_EVENT, invoke, wifiFirmware, isMksWifi, analyze, planWifi, parseApList, signalBars, hostSlug, isDefaultHost, hostLine };
  void loadRustUi().then(ui => ui?.wifi_open(H, log));
}
