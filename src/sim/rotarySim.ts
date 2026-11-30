/**
 * SIMULATION MIT DREHACHSE: Bahnen um das runde Teil wickeln (3D-Ansicht in simView.ts)
 *
 * Gewickelt wird nur noch in Rust (rotarysim.rs, im Fenster als WebAssembly: rotarySimRust.ts wrapFromRust) – die
 * Fassung in TypeScript ist gelöscht. Hier bleiben die Einstellungen und die Tiefe für die Farben. So rechnet Rust:
 *
 * Gezeigt wird das Teil, wie es im Futter liegt: Achse entlang X auf Höhe z = −R (Z 0 = Oberkante des Rohteils),
 * die Bahnen dort, wo der Fräser/Laser das Teil berührt. Zwei Fälle:
 *   - „surface“: G-Code der Zeichnung vor der Umrechnung (Y = mm rundherum auf der Oberfläche) → Winkel = Y / R
 *   - „a“: fertiger G-Code mit A-Achse (Grad), Y = Querfahrt (meist 0, beim Fräsen von mehreren Seiten nicht)
 * Der Fräser steht oben (+Z); bei Winkel θ berührt er die Stelle (y, z) des Teils, die um +X um θ gedreht oben liegt
 * – gleiche Richtung wie cam3d.rs (rotary_field) und rotary3d.ts.
 * Bewegungen mit Drehung werden in Stücke von höchstens 2° geteilt, damit sie auf dem Zylinder rund aussehen.
 * Achse entlang Y: intern gerechnet wie entlang X (X_i = Y, Y_i = −X, siehe rotaryWrap.ts), gezeigt wird das Teil
 * wieder entlang Y. „Drehrichtung umkehren“: A bedeutet die Gegenrichtung.
 * Andere Rohteile: Z 0 liegt bei refRadius über der Achse (R = refRadius) – dieselbe Rechnung stimmt für fertigen
 * G-Code mit A auch beim Vieleck und beim Kegel. Zeichnung auf dem Kegel: Winkel = Weg / örtlicher Radius.
 * Die Tiefe für die Farben kommt je Bewegung aus dem Abstand zur echten Oberfläche (rotaryStock.surfaceRadius).
 * Für den Materialabtrag (simCarve.ts) entstehen nicht runde Bahnen gleich im Raster-System:
 *   Kegel: x = entlang, y = Winkel × größter Radius, z = Abstand zur Achse − örtlicher Radius.
 *   Eckig: x = entlang, y = Stelle im Band (Flächenmitte + Querfahrt), z = Tiefe unter dieser Fläche; dazu die Fläche.
 */
import type { RotaryStock } from "../rotaryStock.ts";

export interface WrapSimOpts {
  aScale?: number;        // Teil-Drehung je Grad A (Rollen-Drehachse: Rolle Ø / Teil Ø, sonst 1)
  along?: "x" | "y";      // Lage der Drehachse
  reverse?: boolean;      // Drehrichtung umgekehrt
  stock?: RotaryStock;    // Form des Rohteils (fehlt = rund mit Radius R)
}

/** Tiefe eines Punkts am gewickelten Teil (Abstand zur Achse − R) – für die Farben nach Tiefe; q = quer zur Achse */
export function radialDepth(q: number, z: number, R: number): number {
  return Math.hypot(q, z + R) - R;
}
