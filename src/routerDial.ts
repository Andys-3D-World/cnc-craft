/**
 * WÄHLRAD DER OBERFRÄSE – hier nur noch Typen; die Stufe rechnet nur Rust (src-tauri/src/inputs.rs,
 * gerufen über routerDial in toolLibrary.ts). Tests: tests/smallPack.test.ts, tests/inputsRust.test.ts
 *
 * Oberfräsen haben kein S-Signal, sondern ein Rad mit Stufen. Aus der Drehzahl des Werkzeugs wird die Stufe.
 * Makita RT0700: Tabelle der Bedienungsanleitung. DeWalt DWP611: 16 000–27 000 gleichmäßig auf 1–6 (Richtwerte).
 * Die echten Drehzahlen weichen je nach Gerät etwas ab.
 */
export type RouterModel = "none" | "makita" | "dewalt" | "own";
export const ROUTER_MODELS: RouterModel[] = ["none", "makita", "dewalt", "own"];
export interface DialPos { pos: number; rpm: number; out: "" | "low" | "high" }

// ---------------- Steifigkeit der Maschine (Schnittdaten-Rechner) ----------------
export type Rigidity = "weak" | "light" | "normal" | "stiff";
export const RIGIDITIES: Rigidity[] = ["weak", "light", "normal", "stiff"];
// Faktor auf Zustellung und Zahnvorschub je Steifigkeit: nur in Rust (cutdata.rs, rigid_k)
