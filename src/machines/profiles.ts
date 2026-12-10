/**
 * MASCHINEN-PROFILE für den Maschinen-Assistenten
 *
 * Jedes Profil stellt ein: Maschinenart (Fräse/Laser/Plasma), Arbeitsfläche, Z-Hub,
 * Baudrate, S-Max ($30), M4 dynamisch und den Nullpunkt.
 *
 * support:
 *   "ok"    – GRBL, läuft direkt
 *   "check" – GRBL bzw. GRBL-ähnlich, sollte laufen; Werte sind Herstellerangaben → bitte prüfen
 *   "later" – eigenes Protokoll, Unterstützung geplant (entwerfen + G-Code speichern geht)
 *
 * protocol: "grbl" (Standard) oder "ruida" (CO₂-Steuerung, Netzwerk/USB, siehe src-tauri/src/ruida.rs)
 *   "no"    – kann (noch) nicht angesteuert werden
 *
 * Maße sind Herstellerangaben. Wer Endschalter hat, holt die echten Werte
 * mit „Bett von Maschine übernehmen“ ($130/$131).
 *
 * Die Listen selbst (Hersteller, Profile, Quellen, Hinweise zu „nicht getestet“) stehen in Rust: src-wasm/profiles.rs.
 */
import type { MachineMode } from "../machineMode";
import { rustOnly } from "../wasm/rustNow.ts";

export type Support = "ok" | "check" | "later" | "no";
export type Origin = "top-left" | "top-right" | "bottom-left" | "bottom-right";

export interface MachineProfile {
  id: string;
  brand: string;          // Schlüssel in BRANDS
  model?: string;         // Modellname (wird nicht übersetzt)
  modelKey?: string;      // … oder Übersetzungs-Schlüssel
  kind: MachineMode;
  w: number; h: number;   // Arbeitsfläche in mm
  z?: number;             // Z-Hub in mm (nur Fräse)
  baud: number;
  sMax: number;           // $30
  dynamic: boolean;       // M4 (Laser)
  origin: Origin;
  support: Support;
  grbl: boolean;          // $$-Werte dürfen geschrieben werden
  protocol?: "grbl" | "marlin" | "ruida" | "k40";
  net?: string;           // Standard-Adresse fürs Netzwerk (z. B. xTool F1: 172.25.3.1:8780)
  action?: "flash-grbl";  // Knopf im Assistenten: GRBL aufspielen (z. B. Estlcam-Arduino)
  board?: string;         // K40: Board-Typ für die Geschwindigkeits-Codes (M2, M3, B2 …)
  notes?: string[];       // Übersetzungs-Schlüssel
  src?: string;           // Quelle der Maße
  /** plotter only: what the plotter section is set to when this profile is chosen (cutter = HPGL, pen plotter = G-code) */
  plotter?: { kind: "cut" | "pen"; format: "hpgl" | "gcode" };
}

export interface Brand { id: string; name?: string; nameKey?: string; icon: string }

let brandList: Brand[] | null = null;
let profileList: MachineProfile[] | null = null;
/** Hersteller-Liste des Assistenten (Tabelle in Rust, src-wasm/profiles.rs; wird einmal geholt) */
export const brands = (): Brand[] => brandList ??= rustOnly<Brand[]>("table", { name: "brands" }, "brands");
/** Alle Maschinenprofile (Tabelle in Rust, src-wasm/profiles.rs; wird einmal geholt) */
export const profiles = (): MachineProfile[] => profileList ??= rustOnly<MachineProfile[]>("table", { name: "profiles" }, "profiles");
