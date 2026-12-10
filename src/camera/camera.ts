/**
 * KAMERA (wie die Kamera-Funktion in LightBurn)
 *
 * Knopf 📷 oben rechts öffnet ein frei verschiebbares Kamera-Fenster:
 *   - Quelle: USB-Webcam (Liste aller Kameras) oder IP-Kamera (ESP32-CAM, mjpg-streamer,
 *     Handy-App „IP Webcam“ …) über eine http-Adresse
 *   - 📸 Foto speichern, ⏺ Video aufnehmen (nur USB-Kamera), ↻ 180° drehen, ⇆ spiegeln
 *   - ▦ Auf Arbeitsfläche: Kamerabild entzerrt UNTER der Zeichnung – so legt man Teile genau
 *     aufs Material/Reststück. Live oder als Standbild, Deckkraft einstellbar
 *   - 🎯 Ausrichten: Assistent – Linse entzerren, dann 4 Punkte anklicken
 *     (Laser brennt dafür 4 Kreuze, oder eigene Punkte wie die Bettecken)
 *   - 🧱 Material (Beta): Platte + Reste erkennen → Material-Platte
 *
 * Kamera, Fenster, Entzerren, Ausrichten und Material laufen in Rust (src-ui/camtech.rs, camw.rs, camwarp.rs,
 * camalign.rs, matw.rs). Hier bleiben die Einstellungen und was Rust über host ruft.
 *
 * Fenster-Lage, Quelle und Ausrichtung werden gemerkt (localStorage → auch in der
 * Einstellungs-Datei, siehe settingsStore.ts).
 * macOS/Windows fragen beim ersten Mal nach der Kamera-Erlaubnis. Linux: falls die Webcam im
 * Programm nicht geht, eine IP-Kamera nehmen (z. B. Handy-App).
 */
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { keysWithPrefix, t } from "../i18n/i18n";
import { cameraUnderlay } from "./cameraOverlay";
import { machine } from "../machine";
import { getMachineMode } from "../machineMode";
import { laserSettings } from "../laserLayers";
import { loadGcodeFromText, startStreaming, streamState } from "../machineStream";
import { applyPlateFromCamera, hasUsedArea } from "../stock";
import { clampCentre, parseOffsetValue } from "./cameraOffsetRust";
import { loadRustUi } from "../rustUi";
import { crosshairHtml, initCameraZero, positionCrosshair, wireCameraZero, zeroPanelHtml, syncCameraZero, stopCrosshairAdjust } from "./cameraZero";

/** Homographie: 9 Werte, zeilenweise */
export type Mat3 = number[];

export interface CamCalib {
  k1: number;
  /** angeklickte Punkte (unverzerrt, normiert) und ihre Bett-Koordinaten in mm */
  pts: { nx: number; ny: number; x: number; y: number }[];
  H: Mat3;               // Bett-mm -> unverzerrt normiert
  srcW: number;          // Bildgröße bei der Ausrichtung (Seitenverhältnis muss passen)
  srcH: number;
  date: string;
}

interface CamSettings {
  source: "device" | "ip" | "";
  deviceId: string;
  url: string;
  rot180: boolean;
  mirror: boolean;
  overlay: boolean;
  opacity: number;
  live: boolean;
  k1: number;
  calib: CamCalib | null;
  win: { x: number; y: number; w: number; h: number } | null;
  /** Fadenkreuz an/aus und seine Mitte im Kamerabild (−0,5 … 0,5, siehe cameraOffset.ts) */
  xh: boolean;
  xhX: number;
  xhY: number;
  /** Fadenkreuz − Werkzeug-Mitte in mm; null = nicht eingestellt */
  offX: number | null;
  offY: number | null;
}

const KEY = "cnc_craft_camera";
export const cam: CamSettings = {
  source: "", deviceId: "", url: "", rot180: false, mirror: false,
  overlay: false, opacity: 0.85, live: true, k1: 0, calib: null, win: null,
  xh: false, xhX: 0, xhY: 0, offX: null, offY: null
};

function load() {
  try { Object.assign(cam, JSON.parse(localStorage.getItem(KEY) || "{}")); } catch { /* Standard */ }
  // Werte können aus einer fremden Einstellungs-Datei kommen und landen in G-Code
  cam.xh = cam.xh === true;
  cam.xhX = clampCentre(cam.xhX);
  cam.xhY = clampCentre(cam.xhY);
  cam.offX = parseOffsetValue(cam.offX);
  cam.offY = parseOffsetValue(cam.offY);
}
export function saveCam() {
  try { localStorage.setItem(KEY, JSON.stringify(cam)); } catch { /* egal */ }
}

let log: (s: string) => void = () => {};
/** Kamera und Fenster aus Rust (src-ui/camtech.rs + camw.rs); null = noch nicht gestartet */
let rui: any = null;

export function setStatus(text: string, warn = false) {
  rui?.camera_window_status(text, warn);
}

/** Kamera, Fenster und Bild auf der Arbeitsfläche aus Rust (src-ui/camtech.rs, Fenster camw.rs, Entzerren
 *  camwarp.rs, Ausrichten camalign.rs, Material matw.rs). Hier bleiben nur das Fadenkreuz-Feld, der Zustand der Maschine
 *  (Kreuze lasern), die Material-Platte (stock.ts) und was Tauri braucht (Speichern, Bild der IP-Kamera) – Rust ruft sie über host. */
async function rustCam(): Promise<any> {
  if (rui) return rui;
  const ui = await loadRustUi();
  if (rui) return rui;
  ui!.camera_init(cam, camTexts(), {
    saveCam,
    log: (s: string) => log(s),
    save: async (bytes: Uint8Array, name: string, ext: string, title: string) => {
      const p = await save({ title, defaultPath: name, filters: [{ name: ext.toUpperCase(), extensions: [ext] }] });
      if (!p) return null;
      await writeFile(String(p), bytes);
      return String(p);
    },
    snapshot: (url: string) => invoke<ArrayBuffer>("camera_snapshot", { url }),
    underlay: cameraUnderlay,
    zero: (cmd: string) => {
      if (cmd === "position") positionCrosshair();
      else if (cmd === "sync") syncCameraZero();
      else if (cmd === "stopAdjust") stopCrosshairAdjust();
      else if (cmd === "wire") wireCameraZero();
    },
    html: () => [zeroPanelHtml(), crosshairHtml()],
    // Material erkennen (matw.rs): die Material-Platte setzt weiter stock.ts
    usedArea: () => hasUsedArea(),
    plate: (w: number, h: number, isUsed: (x: number, y: number) => boolean, label: string) => applyPlateFromCamera(w, h, isUsed, label),
    // Ausrichten (camalign.rs): Zustand der Maschine und Laser-Kreuze laden + starten
    machine: () => ({ mode: getMachineMode(), connected: machine.connected, running: streamState.isRunning, sMax: laserSettings.sMax, dynamic: laserSettings.dynamic }),
    burn: async (code: string) => {
      if (!loadGcodeFromText(code, t("camw.jobName"), log)) return false;
      await startStreaming(() => machine.connected, log);
      return true;
    },
  });
  rui = ui;
  return rui;
}
/** Texte für Rust (Kamera-Fenster und Meldungen) */
function camTexts(): string {
  const keys = [...keysWithPrefix("cam."), ...keysWithPrefix("camw."), ...keysWithPrefix("mat."), "camz.xh", "camz.xhTip", "upd.close", "log.error",
    "dlg.cancel", "laser.power", "laser.speed"];
  return JSON.stringify(Object.fromEntries(keys.map(k => [k, t(k)])));
}

export function initCamera(logFn: (s: string) => void) {
  log = logFn;
  load();
  initCameraZero(logFn);
  cameraUnderlay.opacity = cam.opacity;
  document.getElementById("camera-btn")?.addEventListener("click", async () => { (await rustCam()).camera_toggle(); });
  window.addEventListener("cnc-language-changed", () => { rui?.camera_rebuild(camTexts()); });
  window.addEventListener("resize", () => { rui?.camera_place(); });
  // Bettgröße geändert -> Überlagerung neu rechnen
  ["bed-w", "bed-h"].forEach(id => document.getElementById(id)?.addEventListener("change", () => { if (cam.overlay) rui?.camera_overlay("render"); }));
  // Überlagerung war beim letzten Mal an: Kamera wieder starten (USB braucht die Erlaubnis – still versuchen)
  if (cam.overlay && cam.calib) void rustCam().then(r => r.camera_restore());
}
