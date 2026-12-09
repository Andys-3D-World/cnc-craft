/**
 * MATERIALABTRAG LIVE IN DER SIMULATION
 *
 * Dasselbe Höhenraster wie die 3D-Ansicht (view3d/carveSim.ts): jede Zelle merkt sich, wie hoch dort noch
 * Material steht (Oberkante Z = 0, Unterseite −T). Anders als dort wird es Schritt für Schritt aufgebaut –
 * genau bis zu der Stelle, an der die Simulation (oder der echte Job) gerade steht, auch mitten in einer Bewegung.
 *
 * Vorwärts: nur das Stück seit dem letzten Bild wird eingedrückt. Rückwärts geht das nicht (Material wächst nicht
 * nach) – dafür gibt es Zwischenstände (alle paar Millionen Rechenschritte, als 16-Bit-Zahlen, höchstens ~64 MB).
 * Ein Sprung nimmt den letzten Zwischenstand davor und rechnet von dort weiter.
 * advance() rechnet höchstens ein paar Millisekunden je Bild – große Sprünge holen über mehrere Bilder auf.
 *
 * Nebenbei erkannt (Warnung mit G-Code-Zeile):
 *   Eilgang (G0) oder Fahrt mit Spindel aus, die Material wegnimmt · Schaft über der Schneide oder
 *   Spannzange/Halter berührt das Material
 *
 * Laser und Plasma: statt der Höhe merkt sich jede Zelle die „Energie“ (Dosis), die dort angekommen ist – jede
 * Bewegung zählt je Zelle einmal. Laser: Dosis = Leistung (S / S-Max) × 1000 / Vorschub; ab 0,5 × Dicke (mm) gilt
 * die Stelle als durchgeschnitten, darunter wird sie je nach Dosis dunkler (Brandspur). Plasma: alles im
 * Schnittspalt ist durch, daneben Anlauffarbe.
 *
 * Drehachse: Das Raster ist die abgewickelte Oberfläche (entlang der Achse × rundherum, schließt sich rundum).
 * Die gewickelten Bahnen (rotarySim.ts, Stücke ≤ 2°) werden dafür zurückgerechnet: Winkel × R und Abstand zur
 * Achse − R. Gezeigt wird es wieder um den Zylinder (src-ui/simmat.rs).
 * Andere Rohteile: Das Raster ist genauso die Abwicklung, jede Zelle zählt die Tiefe unter der echten Oberfläche
 * (Bahnen im Raster-System aus rotarySim.ts). Eckig: Der Fräser wirkt nur auf der Fläche, auf der er gerade steht –
 * über die Kante hinaus ist Luft (dass er die Nachbarfläche an der Ecke anschneiden kann, ist nicht nachgebildet).
 * Kegel: Rundherum sind die Zellen am dünnen Ende schmaler (Fräser dort über mehr Zeilen), und entlang der Achse
 * steigt die Oberfläche unter dem waagerechten Fräser an.
 */
import type { SimProgram } from "./gcodeParser.ts";
import type { ToolGeom } from "../toolGraphics.ts";
import { carveInRust } from "./simCarveRemote.ts";
import { liveCarveBody } from "./simCarveRust.ts";
import type { RotaryStock } from "../rotaryStock.ts";
import { rustNow, rustNowBin } from "../wasm/rustNow.ts";

/** Plasma: Dosis im Schnittspalt (immer „durch“) und daneben (Anlauffarbe) */
export const PLASMA_CUT = 100, PLASMA_HEAT = 0.6;

/** mill = Höhe abtragen · laser/plasma = Dosis sammeln */
export type CarveKind = "mill" | "laser" | "plasma";

export type WarnKind = "rapid" | "spindleOff" | "shank" | "holder";
export interface CarveWarning { line: number; kind: WarnKind }

/** Fräser mit Schaft, Spannzange und Spindel (vereinfacht, für Anzeige und Kollision) */
export interface ToolHolder {
  R: number;          // Schneiden-Radius
  shankR: number;
  fluteLen: number;   // Schneidenlänge (bei V-Fräsern mindestens die Kegelhöhe)
  stickout: number;   // so weit ragt das Werkzeug aus der Spannzange
  holderR: number;    // Spannmutter
  holderH: number;
  spindleR: number;
  spindleH: number;
}

/** Maße des Fräsers – rechnet Rust (simcarve.rs holder_for); ohne Antwort ein Halter ohne Größe (nichts zu sehen) */
export function holderFor(tl: ToolGeom | null): ToolHolder {
  const h = rustNow<Pick<ToolHolder, "R" | "shankR" | "fluteLen" | "stickout" | "holderR">>("tool_holder", { tool: tl });
  if (!h) { console.warn("tool_holder: Rust gave no answer"); return { R: 0, shankR: 0, fluteLen: 0, stickout: 0, holderR: 0, holderH: 0, spindleR: 0, spindleH: 0 }; }
  return { ...h, holderH: 18, spindleR: Math.max(26, h.holderR + 6), spindleH: 70 };
}

interface Pos { i: number; u: number }
/** Raster des Materials, wie es Rust festlegt (simcarve.rs grid_for) */
interface CarveGrid { nx: number; ny: number; x0: number; y0: number; cell: number; T: number; cutDose: number }

export interface LiveCarveOptions {
  kind?: CarveKind;
  tools: (ToolGeom | null)[];
  /** Materialdicke (mm); tiefer = durchgefräst, Laser: braucht mehr Dosis zum Durchschneiden */
  thickness: number;
  /** Laser: S-Wert für 100 % · Laserpunkt-Ø (mm) */
  sMax?: number;
  beam?: number;
  /** Plasma: Schnittspalt (mm) */
  kerf?: number;
  /** Rohteil-Platte (Rohteil-Verwaltung, stock.ts), Ecke bei x/y (ohne Angabe 0/0) – null = nur um die Bahnen */
  stock?: { x?: number; y?: number; w: number; h: number } | null;
}

/**
 * Rechnung außerhalb des Fensters (App: Rust, simCarveRust.ts). Ist sie gesetzt, rechnet LiveCarve nicht selbst: Ziel,
 * Fortschritt und Rechnen gehen an sie, sie schreibt die geänderten Zeilen in h und meldet dirty/chunkTouched/warnings.
 */
export interface RemoteCarve {
  setTarget(i: number, u: number): void;
  /** Ergebnisse einarbeiten und den nächsten Schritt anstoßen; true = Raster geändert */
  pump(c: LiveCarve): boolean;
  readonly busy: boolean;
  readonly progress: number;
  close(): void;
}

export class LiveCarve {
  readonly nx: number; readonly ny: number;
  readonly x0: number; readonly y0: number;
  readonly cell: number;
  readonly T: number;
  readonly h: Float32Array;
  /** geänderter Bereich seit dem letzten Hochladen [i0, j0, i1, j1) – null = nichts */
  dirty: [number, number, number, number] | null;
  warnings: CarveWarning[] = [];
  /** ändert sich, wenn eine Warnung dazukommt */
  warnVersion = 0;
  readonly kind: CarveKind;
  /** um die Drehachse: Raster = abgewickelte Oberfläche (y = Winkel × R ab −πR), Radius R */
  readonly cyl: { R: number; alongY: boolean; stock: RotaryStock } | null;
  /** Laser: ab dieser Dosis durchgeschnitten */
  readonly cutDose: number;

  /** Kacheln (64 Zellen) mit Änderungen seit dem letzten Bild: Zeile × 65536 + Spalte; allTouched = alle */
  readonly chunkTouched = new Set<number>();
  allTouched = true;
  private readonly p: SimProgram;
  private readonly tools: (ToolGeom | null)[];
  private readonly sect: Int32Array;
  private readonly holders = new Map<ToolGeom | null, ToolHolder>();
  private target: Pos = { i: 0, u: 0 };
  /** die Rechnung in Rust (App: eigener Faden, Browser und Tests: WebAssembly); null = Rust nicht da, nichts wird gefräst */
  remote: RemoteCarve | null = null;

  /** null = nichts zu fräsen (keine Bewegung unter Z = 0) */
  static create(p: SimProgram, o: LiveCarveOptions): LiveCarve | null {
    const body = liveCarveBody(p, o, [0, 0], undefined, true); // Zeilen als Text: spart eine JSON-Liste aller Zeilen
    const r = body && rustNowBin("live_grid", body);
    if (!r) { console.warn(`live carve: ${body ? "Rust gave no answer" : "program too big"} – no material`); return null; }
    if (!r.head.grid) return null;
    const c = new LiveCarve(p, o, r.head.grid, new Int32Array(r.body));
    // den Materialabtrag rechnet Rust (simcarve.rs; App: eigener Faden, Browser und Tests: WebAssembly)
    carveInRust(c, body);
    return c;
  }

  private constructor(p: SimProgram, o: LiveCarveOptions, g: CarveGrid, sect: Int32Array) {
    const rot = p.rotary;
    this.p = p; this.tools = o.tools.length ? o.tools : [null]; this.sect = sect; this.kind = o.kind ?? "mill";
    this.cyl = rot ? { R: rot.R, alongY: rot.along === "y", stock: rot.stock } : null;
    this.cell = g.cell; this.nx = g.nx; this.ny = g.ny; this.x0 = g.x0; this.y0 = g.y0; this.T = g.T; this.cutDose = g.cutDose;
    this.h = new Float32Array(this.nx * this.ny);
    this.dirty = [0, 0, this.nx, this.ny]; this.allTouched = true;
  }

  get program(): SimProgram { return this.p; }

  /** nicht rund: Winkel des Teils an der aktuellen Stelle (rad) – oben liegt gerade diese Stelle */
  get spinNow(): number | null {
    const th = this.p.rotary?.theta;
    if (!th || !th.length) return null;
    return th[Math.max(0, Math.min(th.length - 1, this.target.i))];
  }

  /** Fräser der Bewegung m */
  toolOf(m: number): ToolGeom | null {
    const p = this.p;
    if (!p.n) return this.tools[0] ?? null;
    const line = p.line[Math.max(0, Math.min(p.n - 1, m))];
    return this.tools[Math.min(this.tools.length - 1, this.sect[line] ?? 0)] ?? null;
  }

  holderOf(m: number): ToolHolder {
    const tl = this.toolOf(m);
    let hd = this.holders.get(tl);
    if (!hd) { hd = holderFor(tl); this.holders.set(tl, hd); }
    return hd;
  }

  /** bis hierher fräsen: Bewegung i zum Anteil u (i = n: alles) */
  setTarget(i: number, u: number) {
    const t = { i: Math.max(0, Math.min(this.p.n, i)), u: i >= this.p.n ? 0 : Math.max(0, Math.min(1, u)) };
    // Ende einer Bewegung = Anfang der nächsten: dort steht die Rechnung danach. Sonst gälte sie als „zu weit“, finge
    // vom Zwischenstand neu an und käme nie zur Ruhe (am Ende der Simulation blieb „Material wird berechnet … 0 %“ stehen)
    if (t.i < this.p.n && t.u >= 1 - 1e-9) { t.i++; t.u = 0; }
    if (t.i === this.target.i && Math.abs(t.u - this.target.u) < 1e-9) return;
    this.target = t;
    this.remote?.setTarget(t.i, t.u);
  }

  /** Rechnung von außen übernehmen (oder zurückgeben): ab jetzt rechnet nur noch sie */
  setRemote(r: RemoteCarve | null) {
    this.remote?.close();
    this.remote = r;
    r?.setTarget(this.target.i, this.target.u);
  }

  /** noch nicht am Ziel */
  get busy(): boolean { return this.remote ? this.remote.busy : false; }

  /** Fortschritt eines großen Sprungs (0…1) */
  get progress(): number { return this.remote ? this.remote.progress : 1; }

  /** einen Schritt der Rust-Rechnung abholen und einarbeiten; true = Raster geändert. Ohne Rust: nichts */
  advance(_ms: number): boolean {
    return this.remote ? this.remote.pump(this) : false;
  }
}
