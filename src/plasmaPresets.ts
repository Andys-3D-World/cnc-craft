/**
 * MATERIAL-VORLAGEN FÜR PLASMA (Plasma-Bibliothek → 📋 Material-Vorlagen)
 *
 * Startwerte je Material, Blechdicke und Geräteklasse (40 A / 60 A Luftplasma mit Pilotzündung, typische
 * Hobby-Geräte). Bewusst vorsichtig aus üblichen Schneidtabellen gemittelt – jedes Gerät, jede Düse und jeder
 * Luftdruck ist anders: immer erst ein Testschnitt (Schnittbild, Schlacke unten, Schnittspalt messen).
 * Faustregeln: zu langsam = viel Schlacke unten; zu schnell = Funken nach vorn, Schnitt geht nicht durch.
 *
 * Die Werte selbst stehen in Rust (src-wasm/plasmapresets.rs); hier nur die Typen und das einmalige Holen.
 */
import { rustOnly } from "./wasm/rustNow.ts";

export type PlasmaMat = "mild" | "stainless" | "alu";
/** Geschwindigkeit mm/min, Schnittspalt, Einstechhöhe, Einstechzeit s, Schneidhöhe, Anfahrlänge (alle mm) */
export interface PlasmaPreset { id: string; mat: PlasmaMat; thick: number; amps: number; speed: number; kerf: number; pierceHeight: number; pierceDelay: number; cutHeight: number; leadIn: number }

let table: { amps: number[]; presets: PlasmaPreset[] } | null = null;
const plasma = () => table ??= rustOnly<{ amps: number[]; presets: PlasmaPreset[] }>("table", { name: "plasmaPresets" }, "plasmaPresets");
/** Geräteklassen in Ampere */
export const plasmaAmps = (): number[] => plasma().amps;
/** Alle Vorlagen */
export const plasmaPresets = (): PlasmaPreset[] => plasma().presets;
