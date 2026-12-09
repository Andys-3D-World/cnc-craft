/**
 * THEMEN-AUSWAHL für die Deko-Generatoren (Anhänger, Steckanhänger, Schattenbox): Auswahlfeld „Thema“ und
 * Auswahllisten, die je nach Thema neu befüllt werden. Die Einträge sind eigene Texte (t()), nichts Fremdes.
 */
import { THEMES, type Theme } from "../themes";

export const isTheme = (v: unknown): v is Theme => typeof v === "string" && (THEMES as string[]).includes(v);
