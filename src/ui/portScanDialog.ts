/**
 * USB-SUCHE: Fenster für die Suche nach GRBL-Steuerungen an den USB-Ports.
 *
 * Startet erst nach dem Klick im Fenster (mit Hinweis): Das Öffnen eines Ports setzt viele Boards zurück.
 * Portnamen kommen vom Gerät → nur als Text einsetzen. Ablauf: src-ui/porth.rs, Fenster: src-ui/port.rs.
 */
import { listen } from "@tauri-apps/api/event";
import { t, keysWithPrefix } from "../i18n/i18n";
import { portScan, portScanCancel, PortHit } from "../machine";
import { loadRustUi } from "../rustUi";

export async function openPortScanDialog(bauds: number[], log: (s: string) => void, use: (hit: PortHit) => void) {
  return (await loadRustUi())!.port_scan_open({ t, keysWithPrefix, listen, portScan, portScanCancel }, bauds, log, use);
}
