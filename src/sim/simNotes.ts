/**
 * HINWEISE ZUR SIMULATION (ohne Oberfläche): Was steht im G-Code, das die Simulation nicht nachbildet?
 *
 * Eigener G-Code besteht nur aus Bekanntem. Dateien aus anderen Programmen können mehr enthalten: dann würde die Bahn
 * normal aussehen, obwohl die Maschine etwas anderes fährt. Darum gilt: jeder G-Befehl, der hier nicht als bekannt
 * steht, wird mit Zeile gemeldet – nicht nur eine Liste bekannter Problemfälle.
 *
 * Arten:  code = wird nicht nachgebildet, Bahn kann ab dort falsch sein   move = diese Fahrt fehlt im Bild
 *         wcs = anderer Nullpunkt (Lage unbekannt)                       expr = Variablen, Formeln, Schleifen
 *         sub = Unterprogramm/Makro wird nicht ausgeführt                 time = nur die Zeit stimmt nicht
 *         axis = Achse wird nicht gezeichnet
 * Antasten (G38.x) wird nicht gemeldet: das Ergebnis kennt man vorher nie, und danach setzt der Job die Höhe selbst.
 */
export type SimNoteKind = "code" | "move" | "wcs" | "expr" | "sub" | "time" | "axis";
/** line = erste Zeile (0-basiert), count = wie oft */
export interface SimNote { kind: SimNoteKind; code: string; line: number; count: number }
