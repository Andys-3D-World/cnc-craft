/**
 * STOPP-ZÄHLER: jeder Klick auf Stopp zählt eins hoch (main.ts). Abläufe, die mehrere Schritte haben und dazwischen warten
 * (Job-Start vorbereiten, Nullpunkt mit der Kamera anfahren …), merken sich den Stand am Anfang und schicken nichts mehr,
 * sobald er sich geändert hat – ein gestoppter Ablauf bleibt gestoppt. Kein Zugriff auf die Maschine hier.
 */
let stops = 0;

/** Stopp wurde gedrückt (vor allem anderen im Stopp-Knopf aufrufen) */
export function noteStop(): void { stops++; }

/** aktueller Stand; ein anderer Wert als beim Start eines Ablaufs = inzwischen gestoppt */
export function stopCount(): number { return stops; }
