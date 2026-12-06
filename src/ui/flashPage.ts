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
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { readFile } from "@tauri-apps/plugin-fs";
import { openUrl } from "@tauri-apps/plugin-opener";
import { t, T, tip } from "../i18n/i18n";
import { machine, MACHINE_EVENT, listPorts, connect, disconnect, sendAndWait, PortInfo, lastBoardInfo, fmtBuildDate } from "../machine";
import { rustDraw } from "./rustLists";
import { options } from "../editor/editorState";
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

/** Boards, die man auswählen kann – nur dafür passende Dateien werden angenommen */
interface Board {
  id: string;
  nameKey?: string;      // Übersetzung …
  name?: string;         // … oder fester Name
  kind: "esp" | "avr" | "manual";   // manual = kann CNC Craft nicht flashen (z. B. ATmega2560, STM32) – nur Anleitung
  chipId?: number;       // ESP: 0 = ESP32, 9 = ESP32-S3 …
  chip: string;
  flash?: number;        // Flash-Größe in Bytes (falls sicher bekannt)
  maxHex?: number;       // AVR: größte erlaubte Programmgröße
  max?: boolean | null;  // MKS DLC32: true = MAX, false = normales DLC32
  links: string[];       // Schlüssel aus LINKS
  fwExpect?: string;     // dieser Text steht in einer grblHAL-Firmware für genau dieses Board
  /** Eigene grblHAL-Anleitung dieses Boards: Texte fl.hal.<halGuide>.howto / .after / .web.
   *  Jedes Board bekommt seine eigene – ohne Eintrag wird keine Anleitung gezeigt. */
  halGuide?: string;
  /** Eigene Anleitung „Original-Firmware aufspielen“: Texte fl.orig.<origGuide>.howto / .after */
  origGuide?: string;
  /** Own title and button text for that guide (i18n keys) – without them the MKS texts fl.orig.title / fl.orig.open are used */
  origTitle?: string;
  origOpen?: string;
  /** kind "manual": Schlüssel der Anleitung, wie man die Firmware ohne CNC Craft aufspielt */
  manualGuide?: string;
  /** Own title for that guide (i18n key), e.g. a board without any firmware – default fl.manual.title */
  manualTitle?: string;
}

const BOARDS: Board[] = [
  { id: "mks-dlc32-max", name: "MKS DLC32 MAX (V1.0 / V1.2)", kind: "esp", chipId: 9, chip: "ESP32-S3", flash: 8 * 1048576, max: true, links: ["fl.link.mksMax", "fl.link.grblhal"],
    fwExpect: "MKS DLC32 MAX", halGuide: "max", origGuide: "max" },
  { id: "mks-dlc32", name: "MKS DLC32 (V2.0 / V2.1)", kind: "esp", chipId: 0, chip: "ESP32", max: false, links: ["fl.link.mks", "fl.link.fluidnc", "fl.link.grblhal"],
    fwExpect: "MKS DLC32 2.", origGuide: "dlc32" },
  // FluidNC boards: own guides (fl.orig.<guide>.howto/.after) – install with the FluidNC Web Installer, update here at 0x10000
  { id: "pibot-v588-ultra", name: "PiBot Controller V5.88 Ultra", kind: "esp", chipId: 9, chip: "ESP32-S3", flash: 8 * 1048576, links: ["fl.link.pibot588", "fl.link.fluidnc", "fl.link.grblhal"],
    origGuide: "pb588", origTitle: "fl.orig.pb588.title", origOpen: "fl.orig.pibot.open" },
  { id: "pibot-v496-pro", name: "PiBot FluidNC V4.96 Pro", kind: "esp", chipId: 0, chip: "ESP32", links: ["fl.link.pibot", "fl.link.fluidnc", "fl.link.grblhal"],
    origGuide: "pb496", origTitle: "fl.orig.pb496.title", origOpen: "fl.orig.pibot.open" },
  { id: "6pack", name: "6 Pack CNC Controller (DevKit / Integrated ESP32)", kind: "esp", chipId: 0, chip: "ESP32", links: ["fl.link.6pack", "fl.link.fluidnc"],
    origGuide: "6pack", origTitle: "fl.orig.6pack.title", origOpen: "fl.orig.6pack.open" },
  { id: "jackpot", name: "Jackpot CNC Controller (V1 Engineering)", kind: "esp", chipId: 0, chip: "ESP32", links: ["fl.link.jackpot", "fl.link.fluidnc"],
    origGuide: "jackpot", origTitle: "fl.orig.jackpot.title", origOpen: "fl.orig.jackpot.open" },
  { id: "jackpot3", name: "Jackpot3 CNC Controller (V1 Engineering)", kind: "esp", chipId: 0, chip: "ESP32", links: ["fl.link.jackpot3", "fl.link.fluidnc"],
    origGuide: "jp3", origTitle: "fl.orig.jp3.title", origOpen: "fl.orig.jp3.open" },
  // OpenBuilds BlackBox X32: grblHAL from OpenBuilds (bootloader 0x1000, partitions 0x8000, program 0x10000 – OpenBuilds CONTROL)
  { id: "openbuilds-bbx32", name: "OpenBuilds BlackBox X32", kind: "esp", chipId: 0, chip: "ESP32", links: ["fl.link.bbx32", "fl.link.grblhal"],
    origGuide: "bbx32", origTitle: "fl.orig.bbx32.title", origOpen: "fl.orig.bbx32.open" },
  // BTT Rodent: ships with FluidNC. 4 MB flash: header of BTT's firmware files + partitions.bin, V1.1 module …-N4
  { id: "btt-rodent", name: "BIGTREETECH Rodent (V1.0 / V1.1)", kind: "esp", chipId: 0, chip: "ESP32", flash: 4 * 1048576, links: ["fl.link.rodent", "fl.link.fluidnc"],
    origGuide: "rodent", origTitle: "fl.orig.rodent.title", origOpen: "fl.orig.rodent.open" },
  { id: "mega-ramps", name: "Arduino Mega 2560 + RAMPS 1.4", kind: "manual", chip: "ATmega2560", links: ["fl.link.grblMega5x"], manualGuide: "fl.manual.mega" },
  { id: "btt-skr-pro", name: "BTT SKR Pro V1.1 / V1.2", kind: "manual", chip: "STM32F407", links: ["fl.link.grblhal"], manualGuide: "fl.manual.skr" },
  // Sienci SuperLongBoard (STM32F412): flashed with Sienci's gSender (.hex over USB DFU) – CNC Craft only shows the guide
  { id: "sienci-slb", name: "Sienci SuperLongBoard", kind: "manual", chip: "STM32F412", links: ["fl.link.slb"], manualGuide: "fl.manual.slb" },
  // OpenBuilds BlackBox 4X: ATmega328P with Arduino-style auto reset – OpenBuilds' GRBL .hex files (repo root of OpenBuilds CONTROL)
  { id: "openbuilds-bb4x", name: "OpenBuilds BlackBox 4X (GRBL)", kind: "avr", chip: "ATmega328P", maxHex: 32256, links: ["fl.link.bb4x", "fl.link.grbl"],
    origGuide: "bb4x", origTitle: "fl.orig.bb4x.title", origOpen: "fl.orig.bb4x.open" },
  { id: "esp32", nameKey: "fl.board.esp32", kind: "esp", chipId: 0, chip: "ESP32", links: ["fl.link.fluidnc", "fl.link.grblhal"] },
  { id: "esp32s3", nameKey: "fl.board.esp32s3", kind: "esp", chipId: 9, chip: "ESP32-S3", links: ["fl.link.grblhal"] },
  { id: "arduino-uno", nameKey: "fl.board.uno", kind: "avr", chip: "ATmega328P", maxHex: 32256, links: ["fl.link.grbl"] },
  { id: "arduino-nano", nameKey: "fl.board.nano", kind: "avr", chip: "ATmega328P", maxHex: 30720, links: ["fl.link.grbl"] },
  // UNO R4 (Minima / WiFi): Renesas RA4M1 – no GRBL and no grblHAL driver (Nov 2026), so only a warning, no links
  { id: "arduino-uno-r4", name: "Arduino UNO R4 (Minima / WiFi)", kind: "manual", chip: "Renesas RA4M1", links: [],
    manualGuide: "fl.manual.unoR4", manualTitle: "fl.manual.unoR4.title" }
];

const BACKUP_KEY = "cnc_craft_settings_backup";
const BOARD_KEY = "cnc_craft_flash_board";
const LINKS: Record<string, string> = {
  "fl.link.mksMax": "https://github.com/makerbase-mks/MKS-DLC32/tree/main/MKS--DLC32-MAX-main/firmware",
  "fl.link.mks": "https://github.com/makerbase-mks/MKS-DLC32/tree/main/MKS-DLC32-main",
  "fl.link.grbl": "https://github.com/gnea/grbl/releases",
  "fl.link.fluidnc": "https://github.com/bdring/FluidNC/releases",
  "fl.link.grblhal": "https://webbuilder.grblhal.org/",
  // PiBot: YAML-Vorlagen und Anleitungen des Herstellers
  "fl.link.pibot": "https://wiki.pibot.com/doku.php?id=pibot_cnc_laser_series:v496_pro:docs:start",
  "fl.link.pibot588": "https://wiki.pibot.com/doku.php?id=pibot_cnc_laser_series:v588_ultra:docs:start",
  // 6 Pack und Jackpot (FluidNC), Mega + RAMPS (grbl-Mega-5X)
  "fl.link.6pack": "https://github.com/bdring/6-Pack_CNC_Controller/wiki",
  "fl.link.jackpot": "https://docs.v1e.com/electronics/jackpot/",
  "fl.link.jackpot3": "https://docs.v1e.com/electronics/jackpot3/",
  // BTT Rodent: manual, schematic, rodent.yaml and BTT's FluidNC files (folder Firmware)
  "fl.link.rodent": "https://github.com/bigtreetech/Rodent",
  // OpenBuilds CONTROL (contains the firmware flashing tool for the BlackBox X32)
  "fl.link.bbx32": "https://github.com/OpenBuilds/OpenBuilds-CONTROL/releases",
  "fl.link.bb4x": "https://github.com/OpenBuilds/OpenBuilds-CONTROL",
  "fl.link.slb": "https://resources.sienci.com/view/slb-firmware-flashing/",
  "fl.link.grblMega5x": "https://github.com/fra589/grbl-Mega-5X",
  // Weboberfläche für grblHAL (ESP3D-WebUI v3) – muss nach jedem Flashen neu aufs Board
  "fl.link.webuiFile": "https://github.com/luc-github/ESP3D-WEBUI/tree/3.0/dist/CNC/GRBLHal"
};

let board: Board | null = null;
let file: FileInfo | null = null;
let riskOk = false; // „auf eigene Gefahr“ bestätigt (gilt nur für die aktuelle Datei)
let ports: PortInfo[] = [];
let busy = false;
let stage = "";
let pct = 0;
/** Ergebnis des letzten Flashens (ok: Erfolgs-Text als Programm-HTML, sonst Fehler als Text) */
let result: { ok: boolean; head: string; after: string } | null = null;
let log: (s: string) => void = () => {};
/** Schalter „Rust“: die ganze Seite (Prüfen, Sperren, Abläufe, Zeichnen) läuft in Rust (src-ui/flashpw.rs). Alles, was mit
 *  Tauri spricht (flash_*, Ports, Senden, Dateidialog, Datei lesen) und die Byte-Prüfung (inspectBin/inspectHex) bleibt
 *  hier und wird über flashHost gerufen. */
let rf: any = null;
let rustUiFlash: any = null;
/** aus = nur im Zwillings-Test, wenn der Rust-Teil dran ist (die Ereignisse hier tun dann nichts) */
let tsOn = true;

export function flashHost(logFn: (s: string) => void) {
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

/** Nur für den Zwillings-Test: Rust-Teil an (true) oder die Fassung hier (false) */
export function pickFlashPage(rust: boolean): boolean {
  if (!rustUiFlash) return false;
  rustUiFlash.flash_enable(rust);
  tsOn = !rust;
  rf = rust ? rustUiFlash : null;
  return true;
}

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}
const hex = (n: number) => "0x" + n.toString(16).toUpperCase();
const mb = (n: number) => (n / 1048576).toFixed(n >= 1048576 ? 1 : 2) + " MB";
const boardName = (b: Board) => b.nameKey ? t(b.nameKey) : (b.name || b.id);

// ---------------------------------------------------------------------
// Datei prüfen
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

/** .elf prüfen (der Rust-Teil wandelt sie probeweise um) */
async function inspectElf(path: string, name: string): Promise<FileInfo> {
  const info = await invoke<any>("elf_inspect", { path });
  const version = [info.project, info.version].filter(Boolean).join(" ") + (info.idf ? ` (ESP-IDF ${info.idf})` : "");
  return {
    path, name, kind: "elf", size: info.size, chip: info.chip, chipId: info.chip_id, merged: false, offset: 0x10000,
    flashSize: board?.flash || 4 * 1048576, version: version.trim(), warnings: [t("fl.warn.elf")]
  };
}

/** grblHAL-ZIP prüfen (der Rust-Teil liest sie: Teile, Adressen, Chip, Flash-Größe, Board-Name) */
async function inspectZip(path: string, name: string): Promise<FileInfo> {
  const z = await invoke<any>("fw_zip_inspect", { path, expect: board?.fwExpect || null });
  const parts = (z.parts || []) as FileInfo["parts"];
  return {
    path, name, kind: "zip", size: parts!.reduce((a, p) => a + p.size, 0), chip: z.chip, chipId: z.chip_id ?? null,
    merged: true, offset: 0, flashSize: z.needs_flash, version: z.version || "", warnings: [], parts, boardOk: z.board_ok ?? null
  };
}

/**
 * Passt die Datei zum gewählten Board?
 * blocks = Flashen gesperrt, warns = Hinweise (mit „auf eigene Gefahr“ bestätigen)
 */
export function checkFile(b: Board | null, f: FileInfo | null): { blocks: string[]; warns: string[] } {
  const blocks: string[] = [], warns: string[] = [];
  if (!b) { blocks.push(t("fl.chk.noBoard")); return { blocks, warns }; }
  if (b.kind === "manual") { blocks.push(t("fl.chk.manual", { board: boardName(b) })); return { blocks, warns }; }
  if (!f) return { blocks, warns };
  if (b.kind === "avr" && f.kind !== "avr") blocks.push(t("fl.chk.needHex", { board: boardName(b) }));
  if (b.kind === "esp" && f.kind === "avr") blocks.push(t("fl.chk.needBin", { board: boardName(b) }));
  if (b.kind === "avr" && f.kind === "zip") blocks.push(t("fl.chk.needHex", { board: boardName(b) }));
  if (b.kind === "esp" && f.kind !== "avr") {
    if (f.chipId === null) warns.push(t("fl.chk.chipUnknown", { chip: b.chip }));
    else if (f.chipId !== b.chipId) blocks.push(t("fl.chk.wrongChip", { file: ESP_CHIPS[f.chipId] || f.chip, board: boardName(b), chip: b.chip }));
    if (b.flash && f.size + f.offset > b.flash) blocks.push(t("fl.chk.tooBig", { s: mb(b.flash) }));
    if (f.kind === "zip") {
      if (b.flash && f.flashSize > b.flash) blocks.push(t("fl.chk.zipFlash", { need: mb(f.flashSize), have: mb(b.flash) }));
      // grblHAL-Firmware für ein anderes Board? (der Board-Name steht in der Firmware)
      if (f.boardOk === false) (/grblhal/i.test(f.version) ? blocks : warns).push(t("fl.chk.zipBoard", { board: boardName(b) }));
    }
    // MKS: Datei für das andere Modell (MAX ↔ normal)?
    if (b.max !== undefined && b.max !== null && /DLC32/i.test(`${f.name} ${f.version}`)) {
      const fileMax = /MAX/i.test(`${f.name} ${f.version}`);
      if (fileMax !== b.max) blocks.push(t("fl.chk.otherModel", { board: boardName(b) }));
    }
  }
  if (b.kind === "avr" && f.kind === "avr") {
    if (!f.size) blocks.push(t("fl.warn.noHex"));
    else if (b.maxHex && f.size > b.maxHex) blocks.push(t("fl.warn.hexTooBig", { n: f.size }));
  }
  return { blocks, warns };
}

// ---------------------------------------------------------------------
// Darstellung
// ---------------------------------------------------------------------

/** "1.0.10" vs "1.0.4" -> 1 / 0 / -1 (null = nicht vergleichbar) */
function cmpVersion(a: string, b: string): number | null {
  const pa = a.match(/\d+(\.\d+)+/)?.[0].split(".").map(Number);
  const pb = b.match(/\d+(\.\d+)+/)?.[0].split(".").map(Number);
  if (!pa || !pb) return null;
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] ?? 0, y = pb[i] ?? 0;
    if (x !== y) return x > y ? 1 : -1;
  }
  return 0;
}

/** Was ist gerade auf dem Board – und passt die Datei dazu? (Texte; Namen vom Board sind fremder Text) */
function boardCompare(): { now: string; name: string; rest: string; items: { cls: string; text: string }[] } | null {
  const bi = machine.connected && machine.info.version ? { ...machine.info, seen: "" } : lastBoardInfo();
  if (!bi || !bi.version) return null;
  const when = bi.seen ? " · " + t("fl.board.seen", { d: new Date(bi.seen).toLocaleDateString() }) : "";
  const items: { cls: string; text: string }[] = [];
  if (file) {
    const fileName = `${file.version} ${file.name}`;
    const c = cmpVersion(fileName.match(/V?(\d+\.\d+\.\d+)/i)?.[1] || "", bi.version);
    if (c === 1) items.push({ cls: "fl-cmp fl-newer", text: "⬆ " + t("fl.board.newer") });
    else if (c === 0) items.push({ cls: "fl-cmp", text: "＝ " + t("fl.board.same") });
    else if (c === -1) items.push({ cls: "fl-cmp fl-older", text: "⬇ " + t("fl.board.older") });
    // MAX-Datei für normales DLC32 oder umgekehrt?
    const boardMax = /MAX/i.test(bi.name), fileMax = /MAX/i.test(fileName);
    if (/DLC32/i.test(bi.name) && /DLC32/i.test(fileName) && boardMax !== fileMax) {
      items.push({ cls: "sp-warn", text: "⚠ " + t("fl.board.otherModel", { board: bi.name }) });
    }
  }
  return { now: t("fl.board.now"), name: [bi.name, bi.version].filter(Boolean).join(" · "), rest: (bi.date ? ` (${fmtBuildDate(bi.date)})` : "") + when, items };
}

function boardCompareHtml(): string {
  const c = boardCompare();
  if (!c) return "";
  return `<div class="fl-board">${esc(c.now)}: <b>${esc(c.name)}</b>${esc(c.rest)}</div>` + c.items.map(i => `<div class="${i.cls}">${esc(i.text)}</div>`).join("");
}

function portLabel(p: PortInfo) {
  return `${p.name}${p.chip ? " – " + p.chip : ""}${p.product ? " · " + p.product : ""}`;
}

/** Board automatisch vorwählen: gemerkte Wahl, sonst das verbundene / zuletzt gesehene Board */
function guessBoard(): Board | null {
  try {
    const id = localStorage.getItem(BOARD_KEY);
    const b = BOARDS.find(x => x.id === id);
    if (b) return b;
  } catch { /* egal */ }
  const name = (machine.connected ? machine.info.name : lastBoardInfo()?.name) || "";
  if (/DLC32/i.test(name)) return BOARDS.find(x => x.id === (/MAX/i.test(name) ? "mks-dlc32-max" : "mks-dlc32")) || null;
  return null;
}

function setBoard(b: Board | null) {
  board = b;
  riskOk = false;
  try { if (b) localStorage.setItem(BOARD_KEY, b.id); } catch { /* egal */ }
  if (file && file.kind === "elf" && b?.flash) file.flashSize = b.flash;
}

/** Texte der Seite für den Rust-Teil (T()/tip() und Feldnamen) */
const FLASH_TX = ["fl.title", "fl.desc", "fl.step.board", "fl.step.file", "fl.pick", "fl.bundled", "fl.bundledTip", "fl.step.port", "fl.step.backup",
  "fl.restore", "fl.restoreTip", "fl.step.flash", "fl.go", "dlg.cancel", "fl.board.choose", "fl.info.chip", "fl.info.type", "fl.info.size",
  "fl.info.flash", "fl.info.parts", "fl.info.offset", "fl.offsetTip", "fl.info.version", "fl.where", "m.noPorts", "m.scanTip", "fl.baudTip",
  "fl.usbJtag", "fl.willDisconnect", "fl.backupBefore", "fl.risk", "fl.riskHw", "fl.helpTitle", "fl.help"];

function render() {
  const root = document.getElementById("flash-page");
  if (!root) return;
  const sel = (document.getElementById("fl-port") as HTMLSelectElement | null)?.value || machine.port || "";
  const selBaud = (document.getElementById("fl-baud") as HTMLSelectElement | null)?.value || "921600";
  const backup = loadBackup();
  const jtagPort = ports.find(p => p.name === sel)?.chip?.startsWith("ESP32-S3/C3");
  const chk = checkFile(board, file);
  const canFlash = !!board && !!file && !busy && chk.blocks.length === 0 && riskOk;
  const accept = board ? (board.kind === "avr" ? ".hex" : ".bin / .elf / .zip") : "";
  const links = board ? board.links : Object.keys(LINKS).filter(k => k !== "fl.link.webuiFile");   // WebUI-Datei hat eigenen Knopf
  // Schalter „Rust“: die Seite zeichnet src-ui/flashw.rs; Prüfen, Flashen und alle Klicks bleiben hier (bind)
  if (rustDraw("mount_flash_page", root, {
    tx: Object.fromEntries(FLASH_TX.map(k => [k, t(k)])),
    busy,
    boards: BOARDS.map(b => [b.id, `${boardName(b)} – ${b.chip}`, board?.id === b.id]),
    note_kind: board?.manualGuide ? "manual" : board ? "accepts" : "none",
    note_text: board?.manualGuide ? t("fl.chk.manual", { board: boardName(board) }) : board ? t("fl.board.accepts", { files: accept, chip: board.chip }) : t("fl.chk.noBoard"),
    note_title: board?.manualGuide ? t(board.manualTitle || "fl.manual.title") : "",
    note_guide: board?.manualGuide ? t(board.manualGuide) : "",
    compare: boardCompare(),
    pick_dis: busy || !board || board.kind === "manual",
    file_name: file ? file.name : t("fl.noFile"),
    bundled: !board || board.kind === "avr",
    file: file ? {
      chip: file.chip,
      kind_text: file.kind === "avr" ? t("fl.type.hex") : file.kind === "elf" ? t("fl.type.elf") : file.kind === "zip" ? t("fl.type.zip") : file.merged ? t("fl.type.merged") : t("fl.type.app"),
      size: mb(file.size), flash: mb(file.flashSize),
      parts: file.kind === "zip" ? (file.parts || []).map(p => `${p.name} → ${hex(p.offset)}`).join(" · ") : null,
      offset: file.kind !== "avr" && file.kind !== "zip" ? hex(file.offset) : null,
      version: file.version,
    } : null,
    blocks: file ? chk.blocks : [],
    warns: file ? [...file.warnings, ...chk.warns, ...(file.kind === "esp" && file.merged ? [t("fl.warn.mergedResets")] : [])] : [],
    orig: board?.origGuide ? {
      title: t(board.origTitle || "fl.orig.title"), howto: t(`fl.orig.${board.origGuide}.howto`),
      open: board.links[0] ? [LINKS[board.links[0]], t(board.origOpen || "fl.orig.open")] : null,
      after_t: t("fl.hal.afterTitle"), after: t(`fl.orig.${board.origGuide}.after`),
    } : null,
    hal: board?.halGuide ? {
      title: t("fl.hal.title"), howto: t(`fl.hal.${board.halGuide}.howto`), open: [LINKS["fl.link.grblhal"], t("fl.hal.open")],
      after_t: t("fl.hal.afterTitle"), after: t(`fl.hal.${board.halGuide}.after`),
      web_t: t("fl.hal.webTitle"), web: t(`fl.hal.${board.halGuide}.web`), webui: [LINKS["fl.link.webuiFile"], t("fl.hal.webuiFile")],
    } : null,
    links: links.map(k => [LINKS[k], t(k)]),
    ports: ports.map(p => [p.name, portLabel(p), p.name === sel]),
    bauds: !file || file.kind !== "avr" ? ["921600", "460800", "230400", "115200"].map(b => [b, b === selBaud]) : null,
    jtag: !!jtagPort, will_disc: machine.connected,
    backup_text: backup ? t("fl.backupHave", { n: Object.keys(backup.settings).length, date: new Date(backup.date).toLocaleString(), fw: backup.firmware }) : t("fl.backupNone"),
    restore: !!backup,
    risk_on: riskOk, risk_dis: busy || !file || chk.blocks.length > 0, can_flash: canFlash,
    pct: String(pct), stage, result,
  })) { bind(); return; }
  const resultHtml = !result ? "" : result.ok
    ? `<div class="fl-ok">✔ ${result.head}</div>
      <div class="tool-scope">${result.after}</div>`
    : `<div class="fl-err">✕ ${esc(result.head)}</div>`;
  root.innerHTML = `
    <h2>⚡ ${T("fl.title")}</h2>
    <p class="panel-desc">${T("fl.desc")}</p>

    <section class="sp-card">
      <h3>1 · ${T("fl.step.board")}</h3>
      <div class="fl-row">
        <select id="fl-board" ${busy ? "disabled" : ""}>
          <option value="">${t("fl.board.choose")}</option>
          ${BOARDS.map(b => `<option value="${b.id}" ${board?.id === b.id ? "selected" : ""}>${esc(boardName(b))} – ${b.chip}</option>`).join("")}
        </select>
      </div>
      ${board?.manualGuide ? `<div class="sp-warn">⚠ ${t("fl.chk.manual", { board: esc(boardName(board)) })}</div>
        <details class="fl-help fl-hal" open><summary>🛠️ ${t(board.manualTitle || "fl.manual.title")}</summary><div>${t(board.manualGuide)}</div></details>`
        : board ? `<div class="tool-scope">${t("fl.board.accepts", { files: accept, chip: board.chip })}</div>` : `<div class="sp-warn">⚠ ${t("fl.chk.noBoard")}</div>`}
      ${boardCompareHtml()}
    </section>

    <section class="sp-card">
      <h3>2 · ${T("fl.step.file")}</h3>
      <div class="fl-row">
        <button id="fl-pick" class="btn-secondary" ${busy || !board || board.kind === "manual" ? "disabled" : ""}>📂 ${T("fl.pick")}</button>
        <span class="fl-file">${file ? esc(file.name) : t("fl.noFile")}</span>
      </div>
      ${!board || board.kind === "avr" ? `<div class="fl-row">
        <button id="fl-bundled" class="btn-secondary btn-compact" ${busy ? "disabled" : ""} ${tip("fl.bundledTip")}>📦 ${T("fl.bundled")}</button>
      </div>` : ""}
      ${file ? `
      <div class="fl-info">
        <div><span>${t("fl.info.chip")}</span><b>${esc(file.chip)}</b></div>
        <div><span>${t("fl.info.type")}</span><b>${file.kind === "avr" ? t("fl.type.hex") : file.kind === "elf" ? t("fl.type.elf") : file.kind === "zip" ? t("fl.type.zip") : file.merged ? t("fl.type.merged") : t("fl.type.app")}</b></div>
        <div><span>${t("fl.info.size")}</span><b>${mb(file.size)}</b></div>
        ${file.kind === "zip" ? `<div><span>${t("fl.info.flash")}</span><b>${mb(file.flashSize)}</b></div>
        <div class="fl-wide"><span>${t("fl.info.parts")}</span><b>${(file.parts || []).map(p => `${esc(p.name)} → ${hex(p.offset)}`).join(" · ")}</b></div>` : ""}
        ${file.kind !== "avr" && file.kind !== "zip" ? `<div><span>${t("fl.info.offset")}</span><b><input id="fl-offset" class="sp-input" value="${hex(file.offset)}" ${tip("fl.offsetTip")}></b></div>
        <div><span>${t("fl.info.flash")}</span><b>${mb(file.flashSize)}</b></div>` : ""}
        ${file.version ? `<div class="fl-wide"><span>${t("fl.info.version")}</span><b>${esc(file.version)}</b></div>` : ""}
      </div>
      ${chk.blocks.map(w => `<div class="fl-block">⛔ ${esc(w)}</div>`).join("")}
      ${file.warnings.concat(chk.warns).map(w => `<div class="sp-warn">⚠ ${esc(w)}</div>`).join("")}
      ${file.kind === "esp" && file.merged ? `<div class="sp-warn">⚠ ${t("fl.warn.mergedResets")}</div>` : ""}` : ""}
      ${board?.origGuide ? `<details class="fl-help fl-hal"><summary>🏭 ${t(board.origTitle || "fl.orig.title")}</summary>
        <div>${t(`fl.orig.${board.origGuide}.howto`)}</div>
        ${board.links[0] ? `<button class="btn-secondary btn-compact" data-url="${LINKS[board.links[0]]}">🌐 ${t(board.origOpen || "fl.orig.open")}</button>` : ""}
        <h4 class="fl-hal-h">${t("fl.hal.afterTitle")}</h4>
        <div>${t(`fl.orig.${board.origGuide}.after`)}</div>
      </details>` : ""}
      ${board?.halGuide ? `<details class="fl-help fl-hal"><summary>🧩 ${t("fl.hal.title")}</summary>
        <div>${t(`fl.hal.${board.halGuide}.howto`)}</div>
        <button class="btn-secondary btn-compact" data-url="${LINKS["fl.link.grblhal"]}">🌐 ${t("fl.hal.open")}</button>
        <h4 class="fl-hal-h">${t("fl.hal.afterTitle")}</h4>
        <div>${t(`fl.hal.${board.halGuide}.after`)}</div>
        <h4 class="fl-hal-h">${t("fl.hal.webTitle")}</h4>
        <div>${t(`fl.hal.${board.halGuide}.web`)}</div>
        <button class="btn-secondary btn-compact" data-url="${LINKS["fl.link.webuiFile"]}">⬇ ${t("fl.hal.webuiFile")}</button>
      </details>` : ""}
      ${links.length ? `<div class="fl-links">${t("fl.where")} ${links.map(k => `<a href="#" data-url="${LINKS[k]}">${t(k)}</a>`).join(" · ")}</div>` : ""}
    </section>

    <section class="sp-card">
      <h3>3 · ${T("fl.step.port")}</h3>
      <div class="fl-row">
        <select id="fl-port" ${busy ? "disabled" : ""}>${ports.length ? ports.map(p => `<option value="${esc(p.name)}" ${p.name === sel ? "selected" : ""}>${esc(portLabel(p))}</option>`).join("") : `<option value="">${t("m.noPorts")}</option>`}</select>
        <button id="fl-scan" class="btn-secondary btn-icon" ${tip("m.scanTip")} ${busy ? "disabled" : ""}>🔍</button>
        ${!file || file.kind !== "avr" ? `<select id="fl-baud" ${tip("fl.baudTip")} ${busy ? "disabled" : ""}>
          ${["921600", "460800", "230400", "115200"].map(b => `<option ${b === selBaud ? "selected" : ""}>${b}</option>`).join("")}
        </select>` : ""}
      </div>
      ${jtagPort ? `<div class="tool-scope">${t("fl.usbJtag")}</div>` : ""}
      ${machine.connected ? `<div class="tool-scope">${t("fl.willDisconnect")}</div>` : ""}
    </section>

    <section class="sp-card">
      <h3>4 · ${T("fl.step.backup")}</h3>
      <label class="fl-row" style="cursor:pointer;"><input type="checkbox" id="fl-backup" checked ${busy ? "disabled" : ""}> ${t("fl.backupBefore")}</label>
      <div class="tool-scope">${backup ? t("fl.backupHave", { n: Object.keys(backup.settings).length, date: new Date(backup.date).toLocaleString(), fw: esc(backup.firmware) }) : t("fl.backupNone")}</div>
      ${backup ? `<button id="fl-restore" class="btn-secondary btn-compact" ${busy ? "disabled" : ""} ${tip("fl.restoreTip")}>↩ ${T("fl.restore")}</button>` : ""}
    </section>

    <section class="sp-card">
      <h3>5 · ${T("fl.step.flash")}</h3>
      <div class="fl-risk">
        <label><input type="checkbox" id="fl-risk" ${riskOk ? "checked" : ""} ${busy || !file || chk.blocks.length ? "disabled" : ""}>
        <span>${t("fl.risk")}</span></label>
        <div class="tool-scope">${t("fl.riskHw")}</div>
      </div>
      <div class="fl-row">
        <button id="fl-go" class="btn-primary" ${canFlash ? "" : "disabled"}>⚡ ${T("fl.go")}</button>
        ${busy ? `<button id="fl-cancel" class="btn-secondary">✕ ${T("dlg.cancel")}</button>` : ""}
      </div>
      <div class="fl-progress"><div id="fl-bar" style="width:${pct}%"></div></div>
      <div id="fl-stage" class="fl-stage">${esc(stage)}</div>
      ${resultHtml}
      <details class="fl-help"><summary>${t("fl.helpTitle")}</summary><div>${t("fl.help")}</div></details>
    </section>`;
  bind();
}

function bind() {
  const $ = (id: string) => document.getElementById(id);
  $("fl-board")?.addEventListener("change", () => {
    const id = ($("fl-board") as HTMLSelectElement).value;
    setBoard(BOARDS.find(b => b.id === id) || null);
    result = null;
    render();
  });
  $("fl-pick")?.addEventListener("click", pickFile);
  $("fl-bundled")?.addEventListener("click", () => { selectBundledGrbl(); });
  $("fl-scan")?.addEventListener("click", async () => { ports = await listPorts(); render(); });
  $("fl-port")?.addEventListener("change", render);
  $("fl-risk")?.addEventListener("change", () => { riskOk = ($("fl-risk") as HTMLInputElement).checked; render(); });
  $("fl-go")?.addEventListener("click", startFlash);
  $("fl-cancel")?.addEventListener("click", () => { invoke("flash_cancel").catch(() => {}); });
  $("fl-restore")?.addEventListener("click", () => restoreSettings());
  $("fl-offset")?.addEventListener("change", () => {
    const el = $("fl-offset") as HTMLInputElement;
    const v = parseInt(el.value, el.value.trim().toLowerCase().startsWith("0x") ? 16 : 10);
    if (file && Number.isFinite(v) && v >= 0) file.offset = v;
    riskOk = false;
    render();
  });
  document.querySelectorAll<HTMLElement>("#flash-page [data-url]").forEach(a => a.addEventListener("click", (e) => {
    e.preventDefault();
    openUrl(a.dataset.url!).catch(() => log(a.dataset.url!));
  }));
}

// ---------------------------------------------------------------------
// Aktionen
// ---------------------------------------------------------------------

/** Mitgelieferte GRBL-1.1h-Datei für Arduino UNO/Nano auswählen (z. B. statt Estlcam-Firmware) */
export async function selectBundledGrbl(boardId?: "arduino-uno" | "arduino-nano") {
  if (rf) return rf.flash_bundled(boardId);
  return selectBundledGrblTs(boardId);
}

export async function selectBundledGrblTs(boardId?: "arduino-uno" | "arduino-nano") {
  try {
    if (boardId) setBoard(BOARDS.find(b => b.id === boardId) || null);
    else if (!board || board.kind !== "avr") setBoard(BOARDS.find(b => b.id === "arduino-uno") || null);
    const text = await invoke<string>("bundled_firmware", { name: "grbl" });
    file = inspectHex(text, "grbl_v1.1h.20190825.hex", "bundled:grbl");
    file.version = "GRBL 1.1h (20190825)";
    riskOk = false;
    result = null; stage = ""; pct = 0;
    if (!ports.length) ports = await listPorts();
    render();
    log(t("fl.bundledChosen", { btn: t("fl.go") }));
  } catch (e) { log(`${t("log.error")} ${e}`); }
}

async function pickFile() {
  if (!board) { log(t("fl.chk.noBoard")); return; }
  try {
    const ext = board.kind === "avr" ? ["hex"] : ["bin", "elf", "zip"];
    const p = await open({ multiple: false, directory: false, title: t("fl.pick"), filters: [{ name: `Firmware (${ext.map(e => "." + e).join(", ")})`, extensions: ext }] });
    if (!p) return;
    const path = String(typeof p === "object" && p !== null ? (p as any).path : p);
    const name = path.split(/[\\/]/).pop() || path;
    if (/\.zip$/i.test(name)) {
      try { file = await inspectZip(path, name); }
      catch (e) { file = null; log(t("fl.zipFailed", { e: String(e) })); render(); return; }
    } else if (/\.elf$/i.test(name)) {
      try { file = await inspectElf(path, name); }
      catch (e) { file = null; log(t("fl.elfFailed", { e: String(e) })); render(); return; }
    } else {
      const bytes = await readFile(path);
      file = /\.hex$/i.test(name) ? inspectHex(new TextDecoder().decode(bytes), name, path) : inspectBin(bytes, name, path);
    }
    riskOk = false;
    result = null; stage = ""; pct = 0;
    render();
  } catch (e) { log(`${t("log.error")} ${e}`); }
}

interface Backup { date: string; firmware: string; settings: Record<string, string> }
function loadBackup(): Backup | null {
  try { const r = localStorage.getItem(BACKUP_KEY); return r ? JSON.parse(r) : null; } catch { return null; }
}

async function backupNow(): Promise<boolean> {
  if (!machine.connected) return false;
  if (machine.settings.size === 0) await sendAndWait("$$", 8000, true);
  if (machine.settings.size === 0) return false;
  const b: Backup = { date: new Date().toISOString(), firmware: `${machine.firmware} ${machine.version}`.trim(), settings: Object.fromEntries(machine.settings) };
  try { localStorage.setItem(BACKUP_KEY, JSON.stringify(b)); } catch { return false; }
  log(t("fl.backupDone", { n: machine.settings.size }));
  return true;
}

async function startFlash() {
  if (!file || busy || !board) return;
  // nochmal prüfen – gesperrte Kombinationen werden nie geflasht
  const chk = checkFile(board, file);
  if (chk.blocks.length) { log(`${t("log.error")} ${chk.blocks[0]}`); return; }
  if (!riskOk) { log(t("fl.riskNeeded")); return; }
  const port = (document.getElementById("fl-port") as HTMLSelectElement).value;
  if (!port) { log(t("m.choosePort")); return; }
  const baud = parseInt((document.getElementById("fl-baud") as HTMLSelectElement | null)?.value || "115200", 10);
  const wantBackup = (document.getElementById("fl-backup") as HTMLInputElement).checked;
  const pinfo = ports.find(p => p.name === port);
  const usbJtag = !!pinfo && pinfo.vid === 0x303a;

  if (!window.confirm(t("fl.confirm", { file: file.name, chip: `${file.chip} → ${boardName(board)}`, port }))) return;

  busy = true; result = null; pct = 0; stage = t("fl.stage.prepare"); render();
  if (wantBackup && machine.connected) {
    const ok = await backupNow();
    if (!ok && !window.confirm(t("fl.confirmNoBackup"))) { busy = false; stage = ""; render(); return; }
  }
  if (machine.connected) await disconnect();

  try {
    const res = file.kind === "zip"
      ? await invoke<string>("flash_zip", { port, path: file.path, baud, usbJtag, flashSize: board.flash || file.flashSize })
      : await invoke<string>("flash_firmware", {
        port, path: file.path, kind: file.kind, offset: file.offset, baud, usbJtag, flashSize: board.flash || file.flashSize
      });
    let info: any = {};
    try { info = JSON.parse(res); } catch { /* egal */ }
    pct = 100;
    stage = t("fl.stage.done");
    result = {
      ok: true, head: t("fl.success", { chip: info.chip || file.chip, kb: Math.round((info.bytes || file.size) / 1024), s: info.seconds ?? "–" }),
      after: t(/grblhal/i.test(file.version) ? "fl.hal.after" : "fl.afterHint"),
    };
    log(t("fl.successLog", { file: file.name }));
  } catch (e) {
    const msg = String(e);
    stage = "";
    result = { ok: false, head: errorHelp(msg), after: "" };
    log(`${t("fl.failedLog")} ${msg}`);
  }
  busy = false;
  riskOk = false;
  render();
}

function errorHelp(msg: string): string {
  if (msg === "no bootloader") return t("fl.err.noBoot");
  if (msg === "cancelled") return t("fl.err.cancelled");
  if (msg.startsWith("wrong chip")) return t("fl.err.wrongChip", { m: msg.replace("wrong chip: ", "") });
  if (msg.startsWith("baud")) return t("fl.err.baud");
  if (msg.includes("too large")) return t("fl.err.tooLarge", { m: msg });
  if (msg.startsWith("verify")) return t("fl.err.verify");
  if (msg.startsWith("elf:")) return t("fl.elfFailed", { e: msg });
  if (msg.startsWith("zip:")) return t("fl.zipFailed", { e: msg });
  if (/busy|denied|Permission|in use|Access/i.test(msg)) return t("fl.err.portBusy", { m: msg });
  return t("fl.err.other", { m: msg });
}

/** Gesicherte Einstellungen zurück aufs Board (verbindet bei Bedarf selbst) */
/** Firmware-Familie: grblHAL / FluidNC / GRBL (inkl. Grbl_ESP32, MKS) */
function fwFamily(fw: string): string {
  return /grblhal/i.test(fw) ? "hal" : /fluidnc/i.test(fw) ? "fluid" : "grbl";
}
/** $-Werte, die bei allen GRBL-Abkömmlingen dasselbe bedeuten (Achsen-Werte und Grundeinstellungen) */
const COMMON_KEYS = new Set<string>([0, 1, 2, 3, 11, 12, 13, 20, 23, 24, 25, 26, 27, 30, 31,
  100, 101, 102, 103, 110, 111, 112, 113, 120, 121, 122, 123, 130, 131, 132, 133].map(n => "$" + n));

async function restoreSettings() {
  const b = loadBackup();
  if (!b || busy) return;
  const port = (document.getElementById("fl-port") as HTMLSelectElement | null)?.value || machine.port;
  if (!window.confirm(t("fl.confirmRestore", { n: Object.keys(b.settings).length, date: new Date(b.date).toLocaleString() }))) return;
  busy = true; stage = t("fl.stage.restore"); pct = 0; render();
  try {
    if (!machine.connected) {
      await connect(port, 115200);
      // warten, bis sich das Board meldet
      const t0 = Date.now();
      while (!machine.firmware && Date.now() - t0 < 10000) await new Promise(r => setTimeout(r, 200));
    }
    await sendAndWait("$$", 8000, true);
    // Andere Firmware als beim Sichern (z. B. MKS -> grblHAL)? Dann bedeuten viele Nummern etwas anderes –
    // nur die Werte zurückspielen, die bei GRBL, grblHAL, Grbl_ESP32/MKS gleich sind
    const changedFw = fwFamily(b.firmware) !== fwFamily(`${machine.firmware} ${machine.version}`);
    if (changedFw) log(t("fl.restoreCommonOnly", { from: b.firmware || "?", to: `${machine.firmware} ${machine.version}`.trim() }));
    const keys = Object.keys(b.settings).filter(k => machine.settings.has(k) && machine.settings.get(k) !== b.settings[k]
      && (!changedFw || COMMON_KEYS.has(k)));
    let ok = 0, fail = 0;
    for (let i = 0; i < keys.length; i++) {
      const r = await sendAndWait(`${keys[i]}=${b.settings[keys[i]]}`, 4000, true);
      if (r.ok) ok++; else fail++;
      pct = Math.round(((i + 1) / keys.length) * 100);
      const bar = document.getElementById("fl-bar"); if (bar) bar.style.width = pct + "%";
    }
    await sendAndWait("$$", 8000, true);
    stage = t("fl.restored", { ok, fail, same: Object.keys(b.settings).length - keys.length });
    log(stage);
  } catch (e) {
    stage = "";
    log(`${t("log.error")} ${e}`);
  }
  busy = false;
  render();
}

export async function initFlashPage(logFn: (s: string) => void) {
  if (!options.rust2d) return initFlashPageTs(logFn);
  const ui = await loadRustUi();
  if (!ui?.flash_init) return initFlashPageTs(logFn);
  rustUiFlash = ui;
  rf = ui;
  ui.flash_init(flashHost(logFn));
}

export async function initFlashPageTs(logFn: (s: string) => void) {
  log = logFn;
  board = guessBoard();
  try {
    await listen("flash-progress", (e: any) => {
      if (!tsOn) return;
      const p = e.payload || {};
      const key = `fl.stage.${p.stage}`;
      stage = t(key) === key ? String(p.stage) : t(key);
      if (p.stage === "chip" && p.msg) stage += `: ${p.msg}`;
      if (p.stage === "write" && p.total) {
        pct = Math.round((p.done / p.total) * 100);
        stage += ` ${pct}%`;
      }
      const bar = document.getElementById("fl-bar");
      const st = document.getElementById("fl-stage");
      if (bar) bar.style.width = `${pct}%`;
      if (st) st.textContent = stage;
    });
  } catch { /* Browser-Test */ }
  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    if (!tsOn) return;
    const { type } = (e as CustomEvent).detail || {};
    if (type === "info" && !board) board = guessBoard();
    if ((type === "connected" || type === "disconnected" || type === "info") && !busy) render();
  });
  window.addEventListener("cnc-language-changed", () => { if (tsOn) render(); });
  // Ports erst holen, wenn der Reiter geöffnet wird
  document.querySelector('[data-tab="tab-flash"]')?.addEventListener("click", async () => { if (!tsOn) return; ports = await listPorts(); if (!busy) render(); });
  render();
}
