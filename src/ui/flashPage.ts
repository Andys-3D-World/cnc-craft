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
 * Die ganze Seite (Boards, Prüfen, Sperren, Abläufe, Zeichnen) läuft in Rust (src-ui/flashpw.rs), die Byte-Prüfung
 * der Dateien in src-ui/flinsp.rs. Hier bleibt nur, was mit Tauri spricht (flash_*, Ports, Senden, Dateidialog,
 * Datei lesen) – Rust ruft das über flashHost.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { openUrl } from "@tauri-apps/plugin-opener";
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, listPorts, connect, disconnect, sendAndWait, lastBoardInfo, fmtBuildDate } from "../machine";
import { loadRustUi } from "../rustUi";

/** der Rust-Teil der Seite, sobald er läuft */
let rf: any = null;

function flashHost(logFn: (s: string) => void) {
  return {
    t, log: (s: string) => logFn(s), machine, MACHINE_EVENT, lastBoardInfo, fmtBuildDate, listPorts, connect, disconnect, sendAndWait,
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

/** Mitgelieferte GRBL-1.1h-Datei für Arduino UNO/Nano auswählen (z. B. statt Estlcam-Firmware) – macht der Rust-Teil */
export async function selectBundledGrbl(boardId?: "arduino-uno" | "arduino-nano") {
  if (rf) return rf.flash_bundled(boardId);
}

export async function initFlashPage(logFn: (s: string) => void) {
  const ui = await loadRustUi();
  rf = ui;
  ui!.flash_init(flashHost(logFn));
}
