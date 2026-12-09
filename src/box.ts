/**
 * BOX-GENERATOR (wie boxes.py): Kiste mit Fingerzinken zum Lasern oder Fräsen
 *
 * Die Platten rechnet nur noch Rust (src-tauri/src/boxgen.rs – in der App und im Fenster als WebAssembly, boxGen.ts über
 * dialogCalc). Hier bleiben die Arten und die Bausteine, die andere Dateien im Fenster noch brauchen. So baut Rust die Kiste:
 *
 * Sechs (oder fünf, ohne Deckel) Platten: Boden, Deckel, vorne, hinten, links, rechts.
 * Jede Kante zwischen zwei Platten ist in eine ungerade Zahl Abschnitte geteilt; abwechselnd ragt die
 * eine oder die andere Platte bis an die Außenkante (Finger) – die andere ist dort um die Materialstärke
 * zurückgesetzt (Schlitz). Die Eck-Würfel (t × t × t) gehören immer der vorderen/hinteren Platte.
 *
 * Regeln (damit alles zusammenpasst):
 *   vorne/hinten  mit allen anderen: ungerade Abschnitte + die Ecken
 *   links/rechts  mit vorne/hinten: gerade Abschnitte; mit Boden/Deckel: ungerade
 *   Boden/Deckel  immer gerade Abschnitte
 * Kerf (Schnittspalt): jede Platte wird um kerf/2 nach außen versetzt → die Teile klemmen leicht.
 * Alle Maße in mm. Fenster: editor/boxGen.ts.
 */

export interface BoxOptions {
  w: number; d: number; h: number; // Breite (X), Tiefe (Y), Höhe (Z)
  inner: boolean;                  // Maße sind Innenmaße
  t: number;                       // Materialstärke
  finger: number;                  // gewünschte Fingerbreite
  lid: boolean;                    // mit Deckel (nur Art „closed“)
  kerf: number;                    // Schnittspalt (Laser ~0,1–0,2 mm)
  type?: BoxType;                  // Art der Box (Standard: closed)
  nx?: number;                     // Sortierkasten: Trennwände quer (parallel zur Front)
  ny?: number;                     // Sortierkasten: Trennwände längs (parallel zu den Seiten)
  overhang?: number;               // Schublade: so viel steht die Blende rundum über (mm)
  shelves?: number;                // Regal: Anzahl Regalbretter
  radius?: number;                 // runde Kiste: Eckenradius außen (mm)
  sides?: number;                  // Vieleck-Kiste: Anzahl Seiten (3 … 12)
  tool?: number;                   // Fräse: Fräser-Durchmesser für Dogbones (0 = keine, Laser)
}

/**
 * Arten (wie in boxes.py):
 *   closed  Kiste mit Deckel       open    offene Kiste
 *   tray    Sortierkasten (offen + Trennwände mit Zapfen in Schlitzen, an Kreuzungen halb eingeschnitten)
 *   handle  Tragekiste (offen + Grifflöcher links/rechts)
 *   drawer  Schublade (offen + größere Frontblende mit Griffloch)
 *   lidbox  Kiste mit Stülpdeckel (offen + Deckel aus zwei Platten: außen + innen als Führung)
 *   slide   Kiste mit Schiebedeckel (vorne niedriger; Leisten innen bilden die Führung für den Deckel)
 *   shelf   Regal (vorne offen, Regalbretter mit Zapfen in Schlitzen der Seitenwände)
 *   traylid Sortierkasten mit Stülpdeckel (Trennwände um eine Materialstärke niedriger)
 *   flex    Runde Kiste: Wand aus einem Streifen mit Biegescharnier (nur Laser), Boden und Ring oben mit Zapfen,
 *           Stoß hinten mit Puzzle-Verschluss, Stülpdeckel
 *   flexcup Runder Becher: wie flex, ohne Deckel (Stifte, Pinsel …)
 *   lantern Laterne / Teelichthaus: geschlossen, Fenster in allen vier Wänden, Abzugsloch im Deckel
 *   coin    Spardose: geschlossen, Münzschlitz im Deckel, rundes Loch im Boden mit Stopfen (zwei Scheiben)
 *   tissue  Taschentuchbox: geschlossen, langes Loch mit runden Enden im Deckel
 *   bird    Vogelhaus / Nistkasten: geschlossen, Einflugloch vorne oben, Lüftungs- und Abflusslöcher
 *   planter Pflanzkasten: offen, Abflusslöcher im Boden
 *   scoop   Karteikasten / Ablage: offen, halbrunde Griffmulde oben in der Front
 *   hex     Vieleck-Kiste (Sechseck …): Wände mit Zapfen in Schlitzen von Boden, innen stoßen die Wände aneinander;
 *           Stülpdeckel. Breite = Breite über die Flächen der Bodenplatte, die Tiefe ergibt sich daraus
 *   dice    Würfelturm: oben offen, drei schräge Rampen mit Zapfen in Schlitzen der Seitenwände, Ausgang unten vorne
 *   cabinet Schubladenschrank: Regal (vorne offen) + je Fach eine passende Schublade mit Blende
 *   pulltop Stülpdeckel zum Abziehen: wie lidbox, dazu eine Fingermulde in der Front
 *   hingetop Klappdeckel: Deckel schwenkt auf eigenen Zapfen in runden Löchern der Seitenwände, liegt vorne auf der Front auf
 *   hingeduo Doppel-Klappdeckel: zwei Deckel, die zu den Seiten aufgehen, auf einer Mittelwand aufliegen (zwei Fächer)
 *   jewel   Schmuckkiste: Klappdeckel + niedrigere Trennwände
 *   money   Geldgeschenk-/Gutschein-Halter: Rückwand, U-Rahmen, Vorderseite mit Fenster – oben offen, drei Lagen verleimen
 *   slidebook Buch: Schuber mit herausziehbarer Lade, Buchdeckel oben/unten stehen an drei Seiten über
 */
export type BoxType = "closed" | "open" | "tray" | "traylid" | "handle" | "drawer" | "lidbox" | "slide" | "shelf" | "flex" | "flexcup" | "lantern" | "coin"
  | "tissue" | "bird" | "planter" | "scoop" | "hex" | "dice" | "cabinet" | "pulltop" | "hingetop" | "hingeduo" | "jewel" | "money" | "slidebook";
export const BOX_TYPES: BoxType[] = ["closed", "open", "lidbox", "slide", "tray", "traylid", "handle", "drawer", "shelf", "flex", "flexcup",
  "lantern", "coin", "tissue", "bird", "planter", "scoop", "hex", "dice", "cabinet", "pulltop", "hingetop", "hingeduo", "jewel", "money", "slidebook"];

export type PanelName = "bottom" | "top" | "front" | "back" | "left" | "right" | "divX" | "divY" | "blende" | "lidOuter" | "lidInner"
  | "slideLid" | "linerSide" | "linerBack" | "railSide" | "railBack" | "shelfBack" | "shelfEnd" | "shelf" | "flexWall" | "flexRing"
  | "plugOuter" | "plugInner" | "hexWall" | "ramp" | "drBottom" | "drEnd" | "drSide" | "drPlate" | "hingeLid" | "moneyBack" | "moneyFrame" | "moneyFront" | "bookCover";
/** holes: Ausschnitte in der Platte (Schlitze, Grifflöcher); lines: offene Schnitte (Biegescharnier) */
export interface Panel {
  name: PanelName; w: number; h: number; pts: { x: number; y: number }[]; holes?: { x: number; y: number }[][]; lines?: { x: number; y: number }[][];
  at?: Place;                                         // Lage in der fertigen Kiste (für die 3D-Ansicht)
  wrap?: { loop: { x: number; y: number }[]; z0: number; z1: number }; // gebogene Wand: Mittellinie (Draufsicht), Höhe
}

/**
 * Lage einer Platte in der fertigen Kiste: Punkt (x, y) der Platte in Tiefe s (0 … Materialstärke) liegt bei
 * o + u·x + v·y + n·s. Kiste: X = Breite, Y = Tiefe (0 = vorne), Z = Höhe (0 = unten).
 */
export type V3 = [number, number, number];
export interface Place { o: V3; u: V3; v: V3; n: V3 }

export type Seg = { a: number; b: number; out: boolean };

