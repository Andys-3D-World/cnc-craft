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
import { profile } from "../view3d/carveSim.ts";
import { MOVE_CUT, type SimProgram } from "./gcodeParser.ts";
import type { ToolGeom } from "../toolGraphics.ts";
import { carveInRust } from "./simCarveRemote.ts";
import { type RotaryStock, isPrism, perimeter, cornerRadius } from "../rotaryStock.ts";

const MAX_CELLS = 3_000_000;
const MAX_SIDE = 4096;           // Textur-Größe, die jede Grafikkarte kann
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

export function holderFor(tl: ToolGeom | null): ToolHolder {
  const R = Math.max(0.05, (tl?.diameter || 3) / 2);
  const cone = profile(tl)(R);
  const shankR = Math.max(0.5, (tl?.shankDia || tl?.diameter || 3) / 2);
  const fluteLen = Math.max(0.5, tl?.fluteLen || 4 * R, Number.isFinite(cone) ? cone : 0);
  const length = Math.max(fluteLen + 5, tl?.length || 38);
  const stickout = Math.max(fluteLen + 3, length * 0.6);
  // ER11 / ER16 / ER20 je nach Schaft
  const holderR = shankR <= 3.6 ? 9.5 : shankR <= 5.1 ? 14 : 17.5;
  return { R, shankR, fluteLen, stickout, holderR, holderH: 18, spindleR: Math.max(26, holderR + 6), spindleH: 70 };
}

/** Abschnitt (Werkzeug) je Zeile: nach jedem M0/M1/M6 kommt der nächste Fräser – wie carveSim.ts */
export function toolSections(lines: string[]): Int32Array {
  const sect = new Int32Array(lines.length + 1);
  let k = 0;
  lines.forEach((l, i) => {
    sect[i] = k;
    if (/^\s*M0?[016]\b/i.test(l.replace(/\([^)]*\)/g, ""))) k++;
  });
  sect[lines.length] = k;
  return sect;
}

interface Pos { i: number; u: number }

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
    const kind = o.kind ?? "mill";
    const sect = toolSections(p.lines);
    const tools = o.tools.length ? o.tools : [null];
    const toolOf = (m: number) => tools[Math.min(tools.length - 1, sect[p.line[m]] ?? 0)] ?? null;
    const spot = kind === "laser" ? Math.max(0.02, (o.beam ?? 0.15) / 2) : Math.max(0.1, (o.kerf ?? 1.5) / 2);
    const g = rasterMoves(p);
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (let m = 0; m < p.n; m++) {
      if (kind === "mill" ? Math.min(g.Z0[m], g.Z1[m]) >= 0 : p.type[m] !== MOVE_CUT) continue;
      const R = kind === "mill" ? Math.max(0.05, (toolOf(m)?.diameter || 3) / 2) : spot * (kind === "plasma" ? 2 : 1);
      x0 = Math.min(x0, g.X0[m] - R, g.X1[m] - R); x1 = Math.max(x1, g.X0[m] + R, g.X1[m] + R);
      y0 = Math.min(y0, g.Y0[m] - R, g.Y1[m] - R); y1 = Math.max(y1, g.Y0[m] + R, g.Y1[m] + R);
    }
    if (!(x1 > x0)) return null;
    const margin = Math.max(4, 0.06 * Math.max(x1 - x0, y1 - y0));
    let a = { x0: x0 - margin, y0: y0 - margin, x1: x1 + margin, y1: y1 + margin };
    // Drehachse: rundherum ganz, entlang der Achse nur um die Bahnen
    if (g.cyl) {
      const st = g.cyl.stock, P = perimeter(st);
      a = isPrism(st) ? { x0: a.x0, x1: a.x1, y0: 0, y1: P } : { x0: a.x0, x1: a.x1, y0: -P / 2, y1: P / 2 };
      // Kegel: ganz zeigen
      if (st.shape === "cone") { a.x0 = Math.min(a.x0, 0); a.x1 = Math.max(a.x1, st.coneLen); }
    }
    // Rohteil-Platte: kleine Platte ganz zeigen, große nur um die Bahnen (Ränder der Platte bleiben echte Kanten)
    const s = g.cyl ? null : o.stock;
    if (s && s.w > 0 && s.h > 0) {
      const sx = s.x ?? 0, sy = s.y ?? 0, sx1 = sx + s.w, sy1 = sy + s.h;
      if (s.w * s.h <= 4 * (a.x1 - a.x0) * (a.y1 - a.y0)) {
        a = { x0: Math.min(sx, x0), y0: Math.min(sy, y0), x1: Math.max(sx1, x1), y1: Math.max(sy1, y1) };
      } else {
        const c = { x0: Math.max(a.x0, Math.min(sx, x0)), y0: Math.max(a.y0, Math.min(sy, y0)), x1: Math.min(a.x1, Math.max(sx1, x1)), y1: Math.min(a.y1, Math.max(sy1, y1)) };
        if (c.x1 > c.x0 && c.y1 > c.y0) a = c;
      }
    }
    const c = new LiveCarve(p, g, kind, tools, sect, a, o);
    // den Materialabtrag rechnet Rust (simcarve.rs; App: eigener Faden, Browser und Tests: WebAssembly)
    carveInRust(c, p, o);
    return c;
  }

  private constructor(p: SimProgram, g: RasterMoves, kind: CarveKind, tools: (ToolGeom | null)[], sect: Int32Array,
    a: { x0: number; y0: number; x1: number; y1: number }, o: LiveCarveOptions) {
    this.p = p; this.tools = tools; this.sect = sect; this.kind = kind; this.cyl = g.cyl;
    const w = a.x1 - a.x0, hh = a.y1 - a.y0;
    // Kleine Teile: nicht feiner als nötig (feiner = viel länger rechnen, sieht man aber nicht). Feine Fräser dürfen feiner.
    const rMin = kind === "mill" ? Math.min(...tools.map(x => Math.max(0.05, (x?.diameter || 3) / 2))) : 0.1;
    let c = Math.max(Math.min(0.08, Math.max(0.03, rMin / 4)), Math.sqrt((w * hh) / MAX_CELLS));
    c = Math.max(c, w / MAX_SIDE, hh / MAX_SIDE);
    // rundherum: ganze Zahl von Zellen, damit sich das Raster genau schließt
    if (g.cyl) c = hh / Math.max(8, Math.round(hh / c));
    this.cell = c;
    this.nx = Math.max(2, Math.ceil(w / c)); this.ny = Math.max(2, g.cyl ? Math.round(hh / c) : Math.ceil(hh / c));
    this.x0 = a.x0; this.y0 = a.y0;
    // Fräsen um die Achse: tiefer als bis zur Achse geht nicht
    this.T = g.cyl && kind === "mill" ? cornerRadius(g.cyl.stock) : Math.max(0.2, Math.min(160, o.thickness));
    this.cutDose = 0.5 * Math.max(0.2, o.thickness);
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

interface RasterMoves {
  X0: ArrayLike<number>; Y0: ArrayLike<number>; Z0: ArrayLike<number>;
  X1: ArrayLike<number>; Y1: ArrayLike<number>; Z1: ArrayLike<number>;
  cyl: { R: number; alongY: boolean; stock: RotaryStock } | null;
  face: Int16Array | null;
}

/**
 * Bewegungen im Raster-System. Ohne Drehachse die des Programms; um die Achse zurück auf die Abwicklung:
 * x = entlang der Achse, y = Winkel × R (stetig, über die Naht hinaus), z = Abstand zur Achse − R
 */
function rasterMoves(p: SimProgram): RasterMoves {
  const rot = p.rotary;
  if (!rot) return { X0: p.x0, Y0: p.y0, Z0: p.z0, X1: p.x1, Y1: p.y1, Z1: p.z1, cyl: null, face: null };
  // Nicht rund: schon fertig im Raster-System
  if (rot.raster) {
    const q = rot.raster;
    return { X0: q.x0, Y0: q.y0, Z0: q.z0, X1: q.x1, Y1: q.y1, Z1: q.z1, cyl: { R: rot.R, alongY: rot.along === "y", stock: rot.stock }, face: q.face };
  }
  const R = rot.R, ay = rot.along === "y", n = p.n;
  const X0 = new Float32Array(n), Y0 = new Float32Array(n), Z0 = new Float32Array(n);
  const X1 = new Float32Array(n), Y1 = new Float32Array(n), Z1 = new Float32Array(n);
  const P = Math.PI * R;
  for (let m = 0; m < n; m++) {
    for (const end of [0, 1]) {
      const x = end ? p.x1[m] : p.x0[m], y = end ? p.y1[m] : p.y0[m], z = end ? p.z1[m] : p.z0[m];
      const along = ay ? y : x, q = ay ? -x : y;
      const v = Math.atan2(q, z + R) * R, d = Math.hypot(q, z + R) - R;
      if (end) {
        let w = v;
        while (w - Y0[m] > P) w -= 2 * P;
        while (w - Y0[m] < -P) w += 2 * P;
        X1[m] = along; Y1[m] = w; Z1[m] = d;
      } else { X0[m] = along; Y0[m] = v; Z0[m] = d; }
    }
  }
  return { X0, Y0, Z0, X1, Y1, Z1, cyl: { R, alongY: ay, stock: rot.stock }, face: null };
}

