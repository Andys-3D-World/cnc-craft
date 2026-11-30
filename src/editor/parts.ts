/**
 * TEILE ERKENNEN: Eine Zeichnung (z.B. aus einer DXF) in einzelne Teile aufteilen.
 *
 * Ein "Teil" = eine Außenkontur + alle Löcher darin + Linien/Gravuren, die darauf liegen.
 * Liegt in einem Loch wieder eine Kontur (Insel), ist das ein eigenes Teil.
 * Jedes Teil bekommt eine eigene Gruppe -> ein Klick wählt genau dieses Teil.
 *
 * Texte (Text-Werkzeug oder Texte aus DXF) bleiben immer als ganzer Text zusammen.
 */
import { partGroupsNow } from "./editMathRust.ts";

/**
 * Vergibt neue groupIds pro Teil. Gibt die Anzahl der Teile zurück.
 * Text-Formen werden nicht verändert. Rechnet nur Rust (editmath.rs, sofort als WebAssembly).
 */
export const assignPartGroups = (shapes: any[]): number => partGroupsNow(shapes);
