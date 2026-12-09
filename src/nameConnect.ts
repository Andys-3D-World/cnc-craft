/**
 * VERBUNDENE NAMEN – die Geometrie rechnet nur Rust (nameconnect.rs, Tests in tests/nameConnect.test.ts)
 *
 * Für den Namen-Generator (editor/nameGen.ts):
 *  - Ritzlinien: wo sich Buchstaben (oder Symbole) überlappen, verschwinden ihre Kanten beim Vereinigen.
 *    Die Kante des späteren (oberen) Teils über den früheren bleibt als Gravurlinie erhalten – so bleibt der
 *    Name lesbar, obwohl er ein Stück ist. Verdeckt ein noch späteres Teil die Kante, fällt sie weg.
 *  - Wachsen: Fläche um d nach außen (Umriss um den Namen, Innenräume gefüllt) oder Fettung (Innenräume bleiben)
 * Alles in mm, Y nach oben. Flächen im Format von polygon-clipping.
 */

export type XY = [number, number];
/** Gravurlinie: offen (Ritzlinie) oder geschlossen (Kontur als Linie) */
export interface ScoreLine { pts: XY[]; closed: boolean }
