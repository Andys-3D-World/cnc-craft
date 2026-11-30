/**
 * LANDSCHAFT als Silhouette – für den Weihnachtsschmuck (zwei Schichten) und die Schattenbox
 *
 * Sanfte Hügel, darauf Tannen (drei Stufen), Jahreszeiten-Teile (Ostereier und Tulpen, Blumen und Bäume, Palmen,
 * Herbstbäume und Pilze, Grabsteine, kahle Bäume und Kürbisse mit leuchtendem Gesicht – seasonShapes.ts), Häuschen (Satteldach, Schornstein, Fenster und Tür als Löcher,
 * damit Licht durchscheint) oder Geschenke (Päckchen mit Band als Schlitz und Schleife). Alles für CNC Craft gezeichnet, Zufall mit Startwert – dasselbe seed gibt dieselbe
 * Landschaft. Die Silhouette ist ein zusammenhängendes Stück: Bäume und Häuser stehen im Hügel.
 *
 * Gerechnet wird nur in Rust (landscape.rs; einzeln über WebAssembly season_parts). Hier bleiben Arten und Einstellungen.
 * Alles in mm, Y nach oben.
 */
export type SceneKind = "none" | "hills" | "trees" | "village" | "gifts" | "easter" | "spring" | "summer" | "autumn" | "halloween";
export const SCENE_KINDS: SceneKind[] = ["none", "hills", "trees", "village", "gifts", "easter", "spring", "summer", "autumn", "halloween"];

export interface SceneOptions {
  x0: number; x1: number;  // Breite der Landschaft
  bottom: number;          // Unterkante (alles darunter ist Material)
  base: number;            // mittlere Höhe der Hügel-Oberkante
  hill: number;            // Höhe der Wellen (± um base)
  item: number;            // Größe von Bäumen/Häusern
  kind: SceneKind;
  seed: number;
  houses?: number;         // Anteil Häuser 0 … 1 (village)
}
