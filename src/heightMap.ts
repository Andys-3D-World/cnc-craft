/**
 * HÖHENKARTE (Oberfläche abtasten, Fräse mit GRBL)
 *
 * Der Taster misst ein Raster von Punkten auf dem Werkstück (ui/probePanel.ts). Gespeichert wird die Höhe jedes
 * Punkts relativ zum ersten Punkt (vorne links). Beim Senden eines Jobs (machineStream.ts) wird jede Z-Angabe um die
 * Höhe an dieser Stelle verschoben – so fräst/graviert die Maschine überall gleich tief, auch auf welligem Material.
 *
 * Damit der Fräser der Oberfläche folgt, werden lange Strecken in kurze Stücke geteilt und Bögen (G2/G3) in
 * kurze Geraden umgewandelt. Alles, was nicht sicher umzurechnen ist (G91 relativ, G20 Zoll, G92/G10, Bohrzyklen,
 * andere Ebenen, Drehachse), wird abgelehnt statt falsch gefräst.
 */
import { t } from "./i18n/i18n";
import { rustNow } from "./wasm/rustNow";

export interface HeightMap {
  x0: number; y0: number;   // erster Punkt (Werkstück-Koordinaten, mm)
  dx: number; dy: number;   // Abstand der Punkte
  nx: number; ny: number;   // Anzahl Punkte
  z: number[];              // Höhe relativ zum ersten Punkt, Zeile für Zeile (z[j * nx + i])
  date: string;
}

const KEY = "cnc_craft_heightmap";
const KEY_ON = "cnc_craft_heightmap_on";
export const HEIGHTMAP_CHANGED = "cnc-heightmap-changed";

let map: HeightMap | null = null;
let enabled = false;

function valid(m: any): m is HeightMap {
  return m && [m.x0, m.y0, m.dx, m.dy].every(Number.isFinite) && Number.isInteger(m.nx) && Number.isInteger(m.ny)
    && m.nx >= 2 && m.ny >= 2 && m.nx <= 50 && m.ny <= 50 && m.dx > 0 && m.dy > 0
    && Array.isArray(m.z) && m.z.length === m.nx * m.ny && m.z.every(Number.isFinite);
}

export function initHeightMap() {
  try {
    const m = JSON.parse(localStorage.getItem(KEY) || "null");
    map = valid(m) ? m : null;
    enabled = localStorage.getItem(KEY_ON) === "1" && !!map;
  } catch { map = null; enabled = false; }
}

export function getHeightMap(): HeightMap | null { return map; }
export function heightMapEnabled(): boolean { return enabled && !!map; }

export function setHeightMap(m: HeightMap | null) {
  map = m && valid(m) ? m : null;
  if (!map) enabled = false;
  try {
    if (map) localStorage.setItem(KEY, JSON.stringify(map)); else localStorage.removeItem(KEY);
    localStorage.setItem(KEY_ON, enabled ? "1" : "0");
  } catch { /* egal */ }
  window.dispatchEvent(new Event(HEIGHTMAP_CHANGED));
}

export function setHeightMapEnabled(on: boolean) {
  enabled = on && !!map;
  try { localStorage.setItem(KEY_ON, enabled ? "1" : "0"); } catch { /* egal */ }
  window.dispatchEvent(new Event(HEIGHTMAP_CHANGED));
}

/** Kleinste/größte Höhe (für die Anzeige) */
export function heightRange(m: HeightMap): { min: number; max: number } {
  return { min: Math.min(...m.z), max: Math.max(...m.z) };
}

export interface Compensated {
  lines: string[];       // umgerechnete Zeilen zum Senden
  origin: number[];      // je gesendeter Zeile: Nummer der Original-Zeile (0-basiert)
  outside: number;       // so viele Original-Zeilen fahren außerhalb der Karte (dort gilt der Rand)
}

/**
 * G-Code mit der Höhenkarte umrechnen – nur in Rust (heightmap.rs; hier sofort als WebAssembly, in der App beim Start
 * über die Brücke: compensateInRust). Wirft einen Fehler (übersetzter Text, key, line), wenn der Code nicht sicher
 * umgerechnet werden kann – dann wird nichts gesendet.
 */
export function compensate(src: string[], m: HeightMap): Compensated {
  const job = { lines: src, map: { x0: m.x0, y0: m.y0, dx: m.dx, dy: m.dy, nx: m.nx, ny: m.ny, z: Array.from(m.z) } };
  const r = rustNow<{ lines: string[]; origin: number[]; outside: number } | { error: string; line: number }>("height_map_check", { job });
  if (!r) throw Object.assign(new Error(t("hm.noRust")), { key: "hm.noRust", line: -1 });
  if ("error" in r) throw Object.assign(new Error(t(r.error, { n: r.line + 1 })), { key: r.error, line: r.line });
  return { lines: r.lines, origin: r.origin, outside: r.outside };
}

initHeightMap();
