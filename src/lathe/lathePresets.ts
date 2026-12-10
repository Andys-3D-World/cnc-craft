/**
 * DREHBANK: gängige Werkzeuge zum Übernehmen. Die Liste (ISO-Geometrie, vorsichtige Startwerte) steht in Rust:
 * src-wasm/lathepresets.rs. Hier nur der Typ und das einmalige Holen.
 */
import type { LatheTool } from "./turn.ts";
import { rustOnly } from "../wasm/rustNow.ts";

export interface LathePreset { group: "rough" | "finish" | "neutral" | "left" | "hss" | "groove" | "drill"; name: string; tool: Omit<LatheTool, "id" | "num" | "name"> }

let list: LathePreset[] | null = null;
/** Alle Vorlagen (einmal aus Rust geholt, nicht beim Laden der Datei) */
export const lathePresets = (): LathePreset[] => list ??= rustOnly<LathePreset[]>("table", { name: "lathePresets" }, "lathePresets");
