/**
 * JAHRESZEITEN-MOTIVE für die Deko-Generatoren (Anhänger, Steckanhänger, Schattenbox) – alles für CNC Craft gezeichnet
 *
 *  - Umrisse: Ei, Hase, Kürbis, Gespenst, Fledermaus, Blume, Schmetterling, Sonne, Muschel, Blatt, Eichel, Pilz
 *  - kleine Motive zum Ausschneiden: Eier, Blumen, Fledermäuse, Kürbisse, Blätter, Sonnen, Schmetterlinge
 *  - Aufsätze: Hasenohren, Hexenhut, Katzenohren, Blätter, Blume
 *  - Landschafts-Teile: Tulpe, Blume, Osterei, runder Baum, Pilz, Palme, Grabstein, kahler Baum, Kürbis mit Gesicht
 *
 * Gerechnet wird nur in Rust (seasonshapes.rs; einzeln über WebAssembly season_parts). Hier bleiben Arten und Listen.
 * Alles in mm bzw. Einheiten, Y nach oben.
 */
import type { MultiPolygon } from "polygon-clipping";

export type SeasonShape = "egg" | "bunny" | "pumpkin" | "ghost" | "bat" | "flower" | "butterfly" | "sun" | "shell" | "leaf" | "acorn" | "mushroom";
export const SEASON_SHAPES: SeasonShape[] = ["egg", "bunny", "pumpkin", "ghost", "bat", "flower", "butterfly", "sun", "shell", "leaf", "acorn", "mushroom"];

export type SeasonMotif = "eggs" | "flowers" | "bats" | "pumpkins" | "leaves" | "suns" | "butterflies";
export const SEASON_MOTIFS: SeasonMotif[] = ["eggs", "flowers", "bats", "pumpkins", "leaves", "suns", "butterflies"];

export type SeasonTopper = "bunny" | "witch" | "cat" | "leaves" | "flower";
export const SEASON_TOPPERS: SeasonTopper[] = ["bunny", "witch", "cat", "leaves", "flower"];

export interface Item { area: MultiPolygon; lights: MultiPolygon }
