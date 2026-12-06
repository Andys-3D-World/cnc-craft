/**
 * BOARD FLASHEN (Reiter "Board flashen")
 *
 *  0. Board wählen (Hersteller/Modell) – danach werden NUR passende Dateien angenommen:
 *       richtige Dateiart (.bin/.elf für ESP32-Boards, .hex für Arduino), richtiger Chip
 *       (ESP32 / ESP32-S3 …), passende Größe. Falsche Dateien werden gesperrt, nicht nur gewarnt.
 *  1. Firmware-Datei wählen – wird sofort geprüft:
 *       .bin (ESP32-Familie): Chip, Komplettdatei oder nur App, Ziel-Adresse, Flash-Größe, Version
 *       .elf (ESP32-Familie): wird beim Flashen in ein startfähiges Abbild umgewandelt (wie esptool elf2image)
 *       .hex (Arduino/GRBL):  Größe, GRBL-Version – GRBL 1.1h ist mitgeliefert
 *  2. Port + Geschwindigkeit wählen
 *  3. $$-Einstellungen vorher sichern (Komplettdateien setzen sie zurück!)
 *  4. „Auf eigene Gefahr“ bestätigen, dann flashen (Rust: src-tauri/src/flash.rs).
 *     Beim Flashen prüft der Rust-Teil zusätzlich den ECHTEN Chip am Board und bricht bei
 *     falschem Chip ab (ESP-Chipkennung bzw. AVR-Signatur).
 *  5. Danach: Einstellungen auf Wunsch zurückspielen
 *     (nach einem Firmware-Wechsel, z. B. MKS -> grblHAL, nur die Werte, die bei beiden dasselbe bedeuten)
 *
 *  grblHAL: Der Web Builder liefert eine .zip (Bootloader, Partitionen, Firmware). Sie wird im Rust-Teil
 *  geprüft (fwzip.rs: Adressen, Chip, Flash-Größe, Board-Name in der Firmware) und in EINEM Durchgang geflasht.
 *
 * Kein esptool, kein avrdude, keine Arduino-IDE nötig.
 *
 * Die ganze Seite (Boards, Prüfen, Sperren, Abläufe, Zeichnen) läuft in Rust (src-ui/flashpw.rs). Hier bleibt nur,
 * was mit Tauri spricht (flash_*, Ports, Senden, Dateidialog, Datei lesen) und die Byte-Prüfung (inspectBin/inspectHex) –
 * Rust ruft das über flashHost.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { openUrl } from "@tauri-apps/plugin-opener";
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, listPorts, connect, disconnect, sendAndWait, lastBoardInfo, fmtBuildDate } from "../machine";
import { loadRustUi } from "../rustUi";

interface FileInfo {
  path: string;
  name: string;
  kind: "esp" | "avr" | "elf" | "zip";
  size: number;
  chip: string;          // "ESP32-S3", "ESP32", … bzw. "ATmega328P (Arduino)"
  chipId: number | null; // ESP-Chipkennung aus dem Datei-Kopf (null = unbekannt)
  merged: boolean;       // Komplettdatei (Bootloader + Partitionen + App)
  offset: number;
  flashSize: number;     // Bytes
  version: string;
  warnings: string[];
  parts?: { name: string; role: string; offset: number; size: number }[]; // nur ZIP
  boardOk?: boolean | null;  // ZIP: steht der Board-Name in der Firmware? (null = nicht prüfbar)
}

/** der Rust-Teil der Seite, sobald er läuft */
let rf: any = null;

function flashHost(logFn: (s: string) => void) {
  return {
    t, log: (s: string) => logFn(s), machine, MACHINE_EVENT, lastBoardInfo, fmtBuildDate, listPorts, connect, disconnect, sendAndWait,
    inspectBin, inspectHex,
    listen: (ev: string, cb: (e: unknown) => void) => listen(ev, cb),
    pickDialog: (o: any) => open(o),
    readFile: (path: string) => readFile(path),
    openUrl: (url: string) => openUrl(url),
    bundled: () => invoke<string>("bundled_firmware", { name: "grbl" }),
    elfInspect: (path: string) => invoke<any>("elf_inspect", { path }),
    zipInspect: (path: string, expect: string | null) => invoke<any>("fw_zip_inspect", { path, expect }),
    flashZip: (port: string, path: string, baud: number, usbJtag: boolean, flashSize: number) =>
      invoke<string>("flash_zip", { port, path, baud, usbJtag, flashSize }),
    flashFirmware: (port: string, path: string, kind: string, offset: number, baud: number, usbJtag: boolean, flashSize: number) =>
      invoke<string>("flash_firmware", { port, path, kind, offset, baud, usbJtag, flashSize }),
    flashCancel: () => invoke("flash_cancel")
  };
}

const hex = (n: number) => "0x" + n.toString(16).toUpperCase();
const mb = (n: number) => (n / 1048576).toFixed(n >= 1048576 ? 1 : 2) + " MB";

// ---------------------------------------------------------------------
// Datei prüfen (Bytes) – ruft der Rust-Teil über flashHost
// ---------------------------------------------------------------------

const ESP_CHIPS: Record<number, string> = { 0: "ESP32", 2: "ESP32-S2", 9: "ESP32-S3", 5: "ESP32-C3", 12: "ESP32-C2", 13: "ESP32-C6", 16: "ESP32-H2" };
const FLASH_SIZES = [1, 2, 4, 8, 16, 32, 64, 128].map(m => m * 1048576);

/** Lesbare Versionsangaben im Binär-Inhalt suchen (z. B. "MKS DLC32 MAX", "V1.0.10", "Grbl 1.1h") */
function findVersion(bytes: Uint8Array, fileName: string): string {
  const fromName = fileName.match(/V\d+\.\d+(\.\d+)?/i)?.[0] || "";
  const n = Math.min(bytes.length, 4 * 1048576);
  let text = "";
  for (let i = 0; i < n; i++) { const c = bytes[i]; text += c >= 32 && c < 127 ? String.fromCharCode(c) : "\n"; }
  const hits = new Set<string>();
  for (const re of [/MKS DLC32[ A-Za-z]*/g, /FluidNC v?\d+\.\d+\.\d+/g, /Grbl[ _]?\d\.\d[a-z]?/g, /grblHAL[ \d.a-z]*/g]) {
    for (const m of text.match(re) || []) { if (m.length < 40) hits.add(m.trim()); if (hits.size > 3) break; }
  }
  const list = [...hits];
  // Version aus dem Dateinamen nur, wenn sie nicht schon im Inhalt steckt
  if (fromName && !list.some(h => h.toLowerCase().includes(fromName.toLowerCase().replace(/^v/, "")))) list.push(fromName);
  return list.slice(0, 3).join(" · ");
}

export function inspectBin(bytes: Uint8Array, name: string, path: string): FileInfo {
  const w: string[] = [];
  let hdr = -1;
  if (bytes[0] === 0xe9) hdr = 0;
  else if (bytes.length > 0x1010 && bytes[0x1000] === 0xe9) hdr = 0x1000;
  if (hdr < 0) w.push(t("fl.warn.noHeader"));
  const chipId = hdr >= 0 ? bytes[hdr + 12] | (bytes[hdr + 13] << 8) : null;
  const chip = chipId !== null ? (ESP_CHIPS[chipId] || `ESP (${chipId})`) : "?";
  // Komplettdatei = Partitionstabelle bei 0x8000
  const merged = bytes.length > 0x8002 && bytes[0x8000] === 0xaa && bytes[0x8001] === 0x50;
  // Bootloader liegt beim ESP32 bei 0x1000, bei S2/S3/C3 bei 0x0
  let offset = 0x10000;
  if (merged) offset = 0;
  else if (hdr >= 0 && chipId !== 0 && bytes.length < 0x8000) offset = 0; // nur Bootloader (S3)
  const fsCode = hdr >= 0 ? bytes[hdr + 3] >> 4 : 2;
  const flashSize = FLASH_SIZES[fsCode] || 4 * 1048576;
  if (!merged) w.push(t("fl.warn.appOnly", { o: hex(offset) }));
  if (bytes.length + offset > flashSize) w.push(t("fl.warn.tooBig", { s: mb(flashSize) }));
  return { path, name, kind: "esp", size: bytes.length, chip, chipId, merged, offset, flashSize, version: findVersion(bytes, name), warnings: w };
}

export function inspectHex(text: string, name: string, path: string): FileInfo {
  const w: string[] = [];
  let max = 0;
  const data: number[] = [];
  let base = 0;
  for (const raw of text.split(/\r?\n/)) {
    const l = raw.trim();
    if (!l.startsWith(":")) continue;
    const b = l.slice(1).match(/../g)?.map(x => parseInt(x, 16)) || [];
    if (b.length < 5) continue;
    const addr = (b[1] << 8) | b[2];
    if (b[3] === 0) {
      for (let i = 0; i < b[0]; i++) { data[base + addr + i] = b[4 + i]; }
      max = Math.max(max, base + addr + b[0]);
    } else if (b[3] === 2) base = ((b[4] << 8) | b[5]) << 4;
    else if (b[3] === 4) base = ((b[4] << 8) | b[5]) << 16;
  }
  const bytes = Uint8Array.from({ length: max }, (_, i) => data[i] ?? 0xff);
  if (!max) w.push(t("fl.warn.noHex"));
  return { path, name, kind: "avr", size: max, chip: "ATmega328P (Arduino Uno/Nano)", chipId: null, merged: false, offset: 0, flashSize: 32768, version: findVersion(bytes, name), warnings: w };
}

/** Mitgelieferte GRBL-1.1h-Datei für Arduino UNO/Nano auswählen (z. B. statt Estlcam-Firmware) – macht der Rust-Teil */
export async function selectBundledGrbl(boardId?: "arduino-uno" | "arduino-nano") {
  if (rf) return rf.flash_bundled(boardId);
}

export async function initFlashPage(logFn: (s: string) => void) {
  const ui = await loadRustUi();
  rf = ui;
  ui!.flash_init(flashHost(logFn));
}
