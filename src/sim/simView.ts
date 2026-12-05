/**
 * 3D-ANSICHT DER FRÄSBAHNEN (ohne Zusatz-Bibliotheken, reines Canvas)
 *
 * Maus:  links ziehen = drehen · rechts/mittel ziehen oder Shift+links = verschieben · Rad = Zoom
 *        links klicken (ohne Ziehen) = Bahn anklicken -> onPick(Zeile)
 * Farben: Schnitte nach Tiefe (hell = flach, dunkel = tief), Eilgänge orange gestrichelt,
 *         Leerfahrten grau. Bereits gefahrene Bahnen kräftig, noch kommende blass.
 * Die Bahnen zeichnet die Grafikkarte (simGl.ts) – flüssig auch bei Millionen Bewegungen. Geht WebGL2 nicht,
 * zeichnet das Canvas sie wie früher selbst.
 * „Material zeigen“: statt der Bahnen das Rohteil, wie es bis hierher abgetragen ist (simCarve.ts), mit Fräser,
 * Spannmutter und Spindel (simCarveGl.ts). Das Raster rechnet in jedem Bild ein paar Millisekunden weiter.
 */
import { SimProgram, MOVE_CUT, MOVE_RAPID, MOVE_TRAVEL } from "./gcodeParser";
import { PathRenderer } from "./simGl";
import { PathRendererRust } from "./simGlRust";
import { options } from "../editor/editorState";
import { rustUiNow } from "../rustUi";
import { sectionAt, cornerRadius, isPrism, type RotaryStock } from "../rotaryStock";
import type { LiveCarve } from "./simCarve";
import { MATERIALS, type Material } from "../materialView";
import { MaterialRenderer } from "./simCarveGl";
import { MaterialRendererRust } from "./simCarveGlRust";
import { SimPainterRust } from "./simPaintRust";
import { measured, rayAt, surfaceHit, type Camera, type MPoint } from "./simMeasure";

export type ViewPreset = "top" | "iso" | "front";

const DEPTH_COLORS = ["#7ff3ff", "#4fd8ff", "#36b3ff", "#3b8cff", "#5a68ff", "#7a4dff", "#9b3dff", "#c03ce0"];
const RAPID_COLOR = "#ff9a3c";
const TRAVEL_COLOR = "#9aa0b4";
const HILITE_COLOR = "#ffd23c";
/** so nah (Pixel) muss ein Klick an einer Bahn liegen */
const PICK_PX = 8;

export class SimView {
  canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  private prog: SimProgram | null = null;
  private bedW = 300;
  private bedH = 300;

  // Kamera
  yaw = -0.6;
  pitch = 0.95;
  scale = 1;
  panX = 0;
  panY = 0;
  private center = { x: 150, y: 150, z: 0 };

  // Fortschritt
  private curIdx = -1;
  private tool = { x: 0, y: 0, z: 0 };
  showRapids = true;
  live = false;
  /** hervorgehobene G-Code-Zeile (-1 = keine) */
  hiLine = -1;

  private dirty = true;
  private drawCtx!: CanvasRenderingContext2D;
  private bgCanvas: HTMLCanvasElement | null = null;
  private bgCtx: CanvasRenderingContext2D | null = null;
  /** Bahnen auf der Grafikkarte zeichnen (false = immer mit dem Canvas, z. B. zum Vergleichen) */
  useGpu = true;
  private gpu = new PathRenderer();
  /** Schalter „Rust“: Bahnen zeichnet Rust (simGlRust.ts); geht das nicht, bleibt es bei gpu */
  private rustGpu: PathRendererRust | null = null;
  private matGpu: MaterialRenderer | MaterialRendererRust = new MaterialRenderer();
  /** Rust hat beim Material versagt: in dieser Simulation nicht noch einmal versuchen */
  private matRustFailed = false;
  /** Schalter „Rust“: Raster/Achsen (unten) und Werkzeug/Hervorhebung/Messen (oben) malt Rust (simPaintRust.ts) */
  private painters: { bg: SimPainterRust; top: SimPainterRust } | null = null;
  private paintRustFailed = false;
  /** während eines Bildes mit Rust: Aufnahme für unten, und die Fläche dazwischen (Bahnen oder Material) */
  private rustBg: CanvasRenderingContext2D | null = null;
  private rustMid: HTMLCanvasElement | null = null;
  /** Material ging gerade nicht: das Bild gleich noch einmal ohne Material */
  private again = false;
  /** Materialabtrag (null = keiner, z. B. Laser, Drehachse) */
  material: LiveCarve | null = null;
  /** Material statt Bahnen zeigen */
  showMaterial = false;
  /** Aussehen des Rohteils (materialView.ts) */
  materialLook: Material = MATERIALS[0];
  /** Maschine drumherum (Bett, Portal, Pratzen, Futter der Drehachse) zeigen; Rollen-Drehachse: Durchmesser der Rollen */
  showMachine = true;
  rollerDia: number | null = null;
  /** Material zeichnen geht nicht (kein WebGL2) – dann wieder Bahnen */
  materialFailed = false;
  /** wie lange das Zeichnen dauert (ms, geglättet) – danach richtet sich die Bildrate im Live-Betrieb */
  drawMs = 0;
  onChange: () => void = () => {};
  /** Messen: Klicks setzen Punkte statt Bahnen zu wählen */
  measuring = false;
  measurePts: MPoint[] = [];
  onMeasure: (pts: MPoint[], hover: MPoint | null) => void = () => {};
  setMeasuring(on: boolean) { this.measuring = on; this.measurePts = []; this.canvas.style.cursor = on ? "crosshair" : ""; this.onMeasure([], null); this.invalidate(); }

  private camera(): Camera {
    return { yaw: this.yaw, pitch: this.pitch, scale: this.scale, ox: this.canvas.width / 2 + this.panX, oy: this.canvas.height / 2 + this.panY, cx: this.center.x, cy: this.center.y, cz: this.center.z };
  }
  /** Punkt unter der Maus: Material (Fräse), sonst die nächste Bahn; null = nichts (auch bei der Drehachse) */
  pointAt(sx: number, sy: number): MPoint | null {
    const p = this.prog;
    if (!p || p.rotary) return null;
    const m = this.material;
    if (this.materialOn && m && !m.cyl) {
      if (m.kind === "mill") return surfaceHit(sx, sy, this.camera(), m);
      const q = rayAt(sx, sy, 0, this.camera());
      return q ? { ...q, z: 0, kind: "flat" } : null;
    }
    const i = this.pick(sx, sy);
    if (i < 0) return null;
    const { PX, PY } = this.projection();
    const ax = PX(p.x0[i], p.y0[i]), ay = PY(p.x0[i], p.y0[i], p.z0[i]), bx = PX(p.x1[i], p.y1[i]), by = PY(p.x1[i], p.y1[i], p.z1[i]);
    // Fang am Anfang/Ende der Bewegung
    if (Math.hypot(sx - ax, sy - ay) < 8) return { x: p.x0[i], y: p.y0[i], z: p.z0[i], kind: "end" };
    if (Math.hypot(sx - bx, sy - by) < 8) return { x: p.x1[i], y: p.y1[i], z: p.z1[i], kind: "end" };
    const dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy, u = l2 > 1e-9 ? Math.max(0, Math.min(1, ((sx - ax) * dx + (sy - ay) * dy) / l2)) : 0;
    return { x: p.x0[i] + (p.x1[i] - p.x0[i]) * u, y: p.y0[i] + (p.y1[i] - p.y0[i]) * u, z: p.z0[i] + (p.z1[i] - p.z0[i]) * u, kind: "path" };
  }
  private drawMeasure() {
    if (!this.measuring || !this.measurePts.length) return;
    const ctx = this.ctx, { PX, PY } = this.projection(), S = (q: MPoint) => [PX(q.x, q.y), PY(q.x, q.y, q.z)] as const;
    ctx.save();
    ctx.setLineDash([]);
    ctx.lineWidth = 2; ctx.strokeStyle = "#ffd23c"; ctx.fillStyle = "#ffd23c";
    const [a, b] = this.measurePts;
    if (b) {
      const [x0, y0] = S(a), [x1, y1] = S(b), label = `${measured(a, b).d3.toFixed(2)} mm`;
      ctx.beginPath(); ctx.moveTo(x0, y0); ctx.lineTo(x1, y1); ctx.stroke();
      ctx.font = "600 13px system-ui, sans-serif"; ctx.textAlign = "center";
      const w = ctx.measureText(label).width + 12, mx = (x0 + x1) / 2, my = (y0 + y1) / 2;
      ctx.fillStyle = "rgba(14,14,18,0.85)"; ctx.fillRect(mx - w / 2, my - 20, w, 20);
      ctx.fillStyle = "#ffd23c"; ctx.fillText(label, mx, my - 6);
    }
    for (const q of this.measurePts) { const [x, y] = S(q); ctx.beginPath(); ctx.arc(x, y, 4, 0, 7); ctx.fill(); }
    ctx.restore();
  }

  /** Klick auf eine Bahn: Zeile (0-basiert) und Index der nächsten Bewegung, -1 = daneben */
  onPick: (line: number, move: number) => void = () => {};

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d")!;
    this.drawCtx = this.ctx;
    this.bindMouse();
    const loop = () => {
      // Materialabtrag ein Stück weiterrechnen (höchstens ~8 ms je Bild)
      const m = this.material;
      if (m && this.showMaterial && m.busy && m.advance(8)) this.dirty = true;
      else if (m && this.showMaterial && m.busy) this.dirty = true;
      if (this.dirty) {
        this.dirty = false;
        const t0 = performance.now();
        this.draw();
        this.drawMs = 0.8 * this.drawMs + 0.2 * (performance.now() - t0);
      }
      // Reiter nicht sichtbar: nur selten nachsehen statt 60-mal in der Sekunde
      if (canvas.offsetParent) requestAnimationFrame(loop); else setTimeout(loop, 250);
    };
    requestAnimationFrame(loop);
  }

  invalidate() { this.dirty = true; }

  setBed(w: number, h: number) { this.bedW = w; this.bedH = h; this.invalidate(); }

  /** Sperrzonen (Spannpratzen) als rote Säulen zeigen: Umriss unten (Z0) und auf der Pratzenhöhe */
  private zones: { pts: { x: number; y: number }[]; height: number }[] = [];
  setZones(z: { pts: { x: number; y: number }[]; height: number }[]) { this.zones = z; this.invalidate(); }

  setProgram(p: SimProgram | null) {
    this.prog = p;
    this.curIdx = -1;
    this.measurePts = [];
    this.fit();
  }

  setProgress(i: number, frac: number, x: number, y: number, z: number) {
    // läuft die Simulation (oder ein Job) gerade weiter? Dann dreht sich der Fräser im Bild
    if (i !== this.curIdx || frac !== this.frac) this.movedAt = performance.now();
    this.curIdx = i;
    this.frac = frac;
    this.tool = { x, y, z };
    this.syncMaterial();
    this.invalidate();
  }
  private frac = 0;
  private movedAt = 0;

  /** Materialabtrag bis zur aktuellen Stelle (noch nicht gestartet / live ohne Stelle: alles bzw. nichts) */
  syncMaterial() {
    const m = this.material, p = this.prog;
    if (!m || !p) return;
    const [i, u] = this.curIdx < 0 ? [this.live ? 0 : p.n, 0] : [this.curIdx, this.frac];
    // Während ein Job läuft, folgt die Anzeige der Maschine und schiebt sich dabei oft ein kleines Stück zurück
    // (geschätzte Position war voraus). Das Material wächst an der Maschine nicht nach: nie rückwärts rechnen – ein
    // Rückschritt hieße neu rechnen (bei Rust bisher vom Anfang, mehrmals je Sekunde: das Fenster hing, Andreas 30.11.)
    if (this.live && this.liveFloor && this.liveFloor.m === m && (i < this.liveFloor.i || (i === this.liveFloor.i && u < this.liveFloor.u))) return;
    this.liveFloor = this.live ? { m, i, u } : null;
    m.setTarget(i, u);
  }
  /** letztes Ziel des Materialabtrags während eines Jobs (je Material) – davor wird nicht mehr gerechnet */
  private liveFloor: { m: LiveCarve; i: number; u: number } | null = null;

  /** Material gerade sichtbar? */
  get materialOn(): boolean { return this.showMaterial && !!this.material && !this.materialFailed; }

  /** Zeile hervorheben (ihre Bahnen kräftig gelb) */
  setHighlight(line: number) {
    if (line === this.hiLine) return;
    this.hiLine = line;
    this.invalidate();
  }

  /** Programm tauschen ohne die Kamera zu verstellen (nach dem Bearbeiten) */
  replaceProgram(p: SimProgram | null) {
    this.prog = p;
    this.invalidate();
  }

  /** Welche Bewegung liegt am Punkt (Pixel im Canvas)? Nächstes Stück in Bildschirm-Abstand, -1 = keine */
  pick(sx: number, sy: number): number {
    const p = this.prog;
    if (!p) return -1;
    const { PX, PY } = this.projection();
    let best = -1, bestD = PICK_PX * PICK_PX;
    for (let i = 0; i < p.n; i++) {
      if (!this.showRapids && p.type[i] !== MOVE_CUT) continue;
      const ax = PX(p.x0[i], p.y0[i]), ay = PY(p.x0[i], p.y0[i], p.z0[i]);
      const bx = PX(p.x1[i], p.y1[i]), by = PY(p.x1[i], p.y1[i], p.z1[i]);
      const dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy;
      const u = l2 > 1e-9 ? Math.max(0, Math.min(1, ((sx - ax) * dx + (sy - ay) * dy) / l2)) : 0;
      const ex = ax + u * dx - sx, ey = ay + u * dy - sy;
      const d = ex * ex + ey * ey;
      // bei Gleichstand gewinnt der Schnitt vor Eilgang/Leerfahrt
      if (d < bestD || (d === bestD && best >= 0 && p.type[i] === MOVE_CUT && p.type[best] !== MOVE_CUT)) { bestD = d; best = i; }
    }
    return best;
  }

  /** Rohteil der Drehachse: Ringe an den Enden und alle 20 mm, Längslinien alle 30°, Achse gestrichelt */
  private drawCylinder(R: number, stock: RotaryStock, xa: number, xb: number, alongY = false) {
    const ctx = this.drawCtx;
    const proj = this.projection();
    // Achse entlang Y: gleiche Zeichnung mit getauschten Rollen (a = entlang, q = quer)
    const PX = (a: number, q: number) => alongY ? proj.PX(q, a) : proj.PX(a, q);
    const PY = (a: number, q: number, z: number) => alongY ? proj.PY(q, a, z) : proj.PY(a, q, z);
    const pad = Math.max(2, 0.03 * (xb - xa));
    const x0 = xa - pad, x1 = xb + pad;
    const pt = (x: number, q: [number, number]) => { const z = q[1] - R; return [PX(x, q[0]), PY(x, q[0], z)]; };
    ctx.save();
    ctx.lineWidth = 1;
    ctx.strokeStyle = "rgba(210, 180, 140, 0.22)";
    ctx.beginPath();
    const rings = [x0, x1];
    for (let x = Math.ceil(x0 / 20) * 20; x < x1; x += 20) if (x > x0 + 1 && x < x1 - 1) rings.push(x);
    for (const x of rings) {
      const sec = sectionAt(stock, x);
      sec.forEach((q, k) => { const [u, v] = pt(x, q); if (k === 0) ctx.moveTo(u, v); else ctx.lineTo(u, v); });
      const [u, v] = pt(x, sec[0]);
      ctx.lineTo(u, v);
    }
    // Längslinien: an jeder Ecke, beim runden Teil/Kegel alle 30°
    const s0 = sectionAt(stock, x0), s1 = sectionAt(stock, x1), every = isPrism(stock) ? 1 : 6;
    for (let k = 0; k < s0.length; k += every) {
      const [u0, v0] = pt(x0, s0[k]), [u1, v1] = pt(x1, s1[k]);
      ctx.moveTo(u0, v0); ctx.lineTo(u1, v1);
    }
    ctx.stroke();
    ctx.strokeStyle = "rgba(255, 255, 255, 0.35)";
    ctx.setLineDash([6, 5]);
    ctx.beginPath();
    ctx.moveTo(PX(x0 - pad, 0), PY(x0 - pad, 0, -R)); ctx.lineTo(PX(x1 + pad, 0), PY(x1 + pad, 0, -R));
    ctx.stroke();
    ctx.restore();
  }

  /** Welt (mm) -> Canvas-Pixel */
  private projection() {
    const W = this.canvas.width, H = this.canvas.height;
    const ox = W / 2 + this.panX, oy = H / 2 + this.panY, s = this.scale;
    const cyaw = Math.cos(this.yaw), syaw = Math.sin(this.yaw), cp = Math.cos(this.pitch), sp = Math.sin(this.pitch);
    const cx0 = this.center.x, cy0 = this.center.y, cz0 = this.center.z;
    const PX = (x: number, y: number) => ox + ((x - cx0) * cyaw - (y - cy0) * syaw) * s;
    const PY = (x: number, y: number, z: number) => oy - (((x - cx0) * syaw + (y - cy0) * cyaw) * cp + (z - cz0) * sp) * s;
    return { PX, PY };
  }

  setView(v: ViewPreset) {
    if (v === "top") { this.yaw = 0; this.pitch = 0; }
    else if (v === "front") { this.yaw = 0; this.pitch = Math.PI / 2; }
    else { this.yaw = -0.6; this.pitch = 0.95; }
    this.fit();
  }

  /** Alles einpassen (Bett + Bahnen) */
  fit() {
    // Mit Programm: auf die Bahnen einpassen (Bett ist dann teils außerhalb), sonst aufs Bett
    const b0 = this.prog && this.prog.n ? this.prog.bounds : null;
    // Drehachse: das ganze runde Teil einpassen, nicht nur die Bahnen
    const R = this.prog?.rotary?.R;
    const ay = this.prog?.rotary?.along === "y";
    const C = this.prog?.rotary ? cornerRadius(this.prog.rotary.stock) : 0; // bis zur äußersten Ecke
    const b = b0 && R ? (ay
      ? { ...b0, minX: Math.min(b0.minX, -C), maxX: Math.max(b0.maxX, C), minZ: Math.min(b0.minZ, -R - C), maxZ: Math.max(b0.maxZ, C - R) }
      : { ...b0, minY: Math.min(b0.minY, -C), maxY: Math.max(b0.maxY, C), minZ: Math.min(b0.minZ, -R - C), maxZ: Math.max(b0.maxZ, C - R) }) : b0;
    // Kegel: die ganze Länge ins Bild
    const st = this.prog?.rotary?.stock;
    if (b && st?.shape === "cone") {
      if (ay) { b.minY = Math.min(b.minY, 0); b.maxY = Math.max(b.maxY, st.coneLen); }
      else { b.minX = Math.min(b.minX, 0); b.maxX = Math.max(b.maxX, st.coneLen); }
    }
    const pad = b ? Math.max(5, 0.05 * Math.max(b.maxX - b.minX, b.maxY - b.minY)) : 0;
    let minX = b ? b.minX - pad : 0, maxX = b ? b.maxX + pad : this.bedW;
    let minY = b ? b.minY - pad : 0, maxY = b ? b.maxY + pad : this.bedH;
    let minZ = b ? Math.min(0, b.minZ) : 0;
    const maxZ = b ? Math.max(0, b.maxZ) : 0;
    // Material: das ganze Rohteil ins Bild
    const m = this.material;
    if (b && m && this.showMaterial && !m.cyl) {
      minX = Math.min(minX, m.x0); maxX = Math.max(maxX, m.x0 + m.nx * m.cell);
      minY = Math.min(minY, m.y0); maxY = Math.max(maxY, m.y0 + m.ny * m.cell);
      minZ = Math.min(minZ, -m.T);
    }
    this.center = { x: (minX + maxX) / 2, y: (minY + maxY) / 2, z: (minZ + maxZ) / 2 };
    // Ausdehnung in der aktuellen Blickrichtung grob abschätzen
    let sxMin = Infinity, sxMax = -Infinity, syMin = Infinity, syMax = -Infinity;
    for (const x of [minX, maxX]) for (const y of [minY, maxY]) for (const z of [minZ, maxZ]) {
      const p = this.rot(x, y, z);
      sxMin = Math.min(sxMin, p.x); sxMax = Math.max(sxMax, p.x);
      syMin = Math.min(syMin, p.y); syMax = Math.max(syMax, p.y);
    }
    const W = this.canvas.width || 600, H = this.canvas.height || 400;
    this.scale = 0.88 * Math.min(W / Math.max(sxMax - sxMin, 1), H / Math.max(syMax - syMin, 1));
    this.panX = -((sxMin + sxMax) / 2) * this.scale;
    this.panY = ((syMin + syMax) / 2) * this.scale;
    this.invalidate();
    this.onChange();
  }

  /** Drehung um die Mitte: ergibt Bildschirm-Koordinaten (y nach oben) vor dem Skalieren */
  private rot(x: number, y: number, z: number) {
    const dx = x - this.center.x, dy = y - this.center.y, dz = z - this.center.z;
    const cy = Math.cos(this.yaw), sy = Math.sin(this.yaw);
    const x1 = dx * cy - dy * sy;
    const y1 = dx * sy + dy * cy;
    const cp = Math.cos(this.pitch), sp = Math.sin(this.pitch);
    return { x: x1, y: y1 * cp + dz * sp };
  }

  private bindMouse() {
    const c = this.canvas;
    let drag: null | { x: number; y: number; mode: "orbit" | "pan"; moved: number } = null;
    c.addEventListener("contextmenu", e => e.preventDefault());
    c.addEventListener("mousedown", e => {
      const mode = e.button === 0 && !e.shiftKey ? "orbit" : "pan";
      drag = { x: e.clientX, y: e.clientY, mode, moved: 0 };
      e.preventDefault();
    });
    c.addEventListener("mousemove", e => {
      if (!this.measuring || drag) return;
      const r = c.getBoundingClientRect();
      this.onMeasure(this.measurePts, this.pointAt((e.clientX - r.left) * (c.width / Math.max(1, r.width)), (e.clientY - r.top) * (c.height / Math.max(1, r.height))));
    });
    window.addEventListener("mousemove", e => {
      if (!drag) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      drag.x = e.clientX; drag.y = e.clientY;
      drag.moved += Math.abs(dx) + Math.abs(dy);
      if (drag.mode === "orbit") {
        this.yaw -= dx * 0.008;
        this.pitch = Math.max(0, Math.min(Math.PI / 2, this.pitch - dy * 0.008));
      } else {
        this.panX += dx; this.panY += dy;
      }
      this.invalidate();
    });
    window.addEventListener("mouseup", e => {
      // kaum bewegt = Klick (kein Drehen) -> Bahn suchen
      if (drag && drag.mode === "orbit" && drag.moved < 4 && e.target === c) {
        const r = c.getBoundingClientRect();
        const sx = (e.clientX - r.left) * (c.width / Math.max(1, r.width));
        const sy = (e.clientY - r.top) * (c.height / Math.max(1, r.height));
        if (this.measuring) {
          const q = this.pointAt(sx, sy);
          if (q) { this.measurePts = this.measurePts.length >= 2 ? [q] : [...this.measurePts, q]; this.onMeasure(this.measurePts, q); this.invalidate(); }
          drag = null;
          return;
        }
        const i = this.pick(sx, sy);
        this.onPick(i >= 0 && this.prog ? this.prog.line[i] : -1, i);
      }
      drag = null;
    });
    c.addEventListener("wheel", e => {
      e.preventDefault();
      const r = c.getBoundingClientRect();
      const mx = e.clientX - r.left - c.width / 2 - this.panX;
      const my = e.clientY - r.top - c.height / 2 - this.panY;
      const f = e.deltaY < 0 ? 1.15 : 1 / 1.15;
      this.scale *= f;
      this.panX -= mx * (f - 1);
      this.panY -= my * (f - 1);
      this.invalidate();
    }, { passive: false });
  }

  /** Material als eigene Ebene: unten Raster/Bett, darüber die Grafikkarte, oben dieses Canvas (Hervorhebung, Maus).
   *  Das Bild nicht mehr von der Grafikkarte ins 2D-Canvas kopieren – das war der größte Bremsklotz. */
  private layers(on: boolean) {
    if (on && !this.bgCanvas) {
      const bg = document.createElement("canvas");
      bg.style.cssText = "position:absolute;left:0;top:0;pointer-events:none;";
      this.bgCanvas = bg;
      this.bgCtx = bg.getContext("2d");
    }
    if (on && this.bgCanvas) this.stack([this.bgCanvas, this.matGpu.canvas]);
    if (this.bgCanvas) this.bgCanvas.style.display = on ? "" : "none";
    this.matGpu.canvas.style.display = on ? "" : "none";
  }

  /** Ebenen in dieser Reihenfolge direkt unter das Canvas legen (nur umhängen, wenn sie nicht schon so liegen) */
  private stack(list: HTMLCanvasElement[]) {
    const parent = this.canvas.parentElement;
    if (!parent) return;
    let n = this.canvas.previousElementSibling, ok = true;
    for (let i = list.length - 1; i >= 0; i--, n = n?.previousElementSibling ?? null) if (n !== list[i]) { ok = false; break; }
    for (const c of list) {
      c.style.position = "absolute"; c.style.left = "0"; c.style.top = "0"; c.style.pointerEvents = "none";
      if (!ok) parent.insertBefore(c, this.canvas);
    }
    this.canvas.style.position = "relative";
  }

  /** Rust-Flächen für Raster und Werkzeug (Schalter „Rust“); null = aus oder geht nicht */
  private rustPainters() {
    const rui = options.rust2d && !this.paintRustFailed ? rustUiNow() : null;
    if (!rui?.View2d) { this.dropPainters(); return null; }
    return this.painters ??= { bg: new SimPainterRust(rui), top: new SimPainterRust(rui) };
  }
  private dropPainters() {
    if (!this.painters) return;
    this.painters.bg.dispose(); this.painters.top.dispose();
    this.painters = null;
    // Bahnen-Flächen lagen als eigene Ebene im Fenster: wieder heraus (der bisherige Weg kopiert sie ins Canvas)
    for (const c of [this.gpu.canvas, this.rustGpu?.canvas]) c?.remove();
  }

  draw() {
    for (let k = 0; k < 2; k++) {
      this.again = false;
      this.drawOnce();
      if (!this.again) break;
    }
  }

  private drawOnce() {
    const pr = this.rustPainters();
    if (!pr) { this.drawScene(); this.drawMeasure(); return; }
    const real = this.ctx, W = this.canvas.width, H = this.canvas.height;
    real.clearRect(0, 0, W, H);
    this.rustMid = null;
    this.ctx = pr.top.begin();
    this.rustBg = pr.bg.begin();
    try { this.drawScene(); this.drawMeasure(); } finally { this.ctx = real; this.rustBg = null; }
    if (this.again) return;
    // nicht mehr gebrauchte Ebenen verstecken, die übrigen der Reihe nach unter das Canvas
    const mid = this.rustMid as HTMLCanvasElement | null;
    for (const c of [this.bgCanvas, this.matGpu.canvas, this.gpu.canvas, this.rustGpu?.canvas]) if (c && c !== mid) c.style.display = "none";
    if (mid) mid.style.display = "";
    this.stack(mid ? [pr.bg.canvas, mid, pr.top.canvas] : [pr.bg.canvas, pr.top.canvas]);
    if (!pr.bg.paint(W, H) || !pr.top.paint(W, H)) {
      this.paintRustFailed = true;
      this.dropPainters();
      this.drawOnce();
    }
  }

  private drawScene() {
    const { canvas } = this;
    const W = canvas.width, H = canvas.height;
    const rustBg = this.rustBg;
    const layered = this.materialOn;
    if (!rustBg) this.layers(layered);
    let ctx = this.ctx;
    if (rustBg) ctx = rustBg;
    else if (layered && this.bgCanvas && this.bgCtx) {
      if (this.bgCanvas.width !== W || this.bgCanvas.height !== H) { this.bgCanvas.width = W; this.bgCanvas.height = H; }
      this.ctx.clearRect(0, 0, W, H);
      ctx = this.bgCtx;
    }
    this.drawCtx = ctx;
    ctx.fillStyle = "#0e0e12";
    ctx.fillRect(0, 0, W, H);

    const s = this.scale;
    const { PX, PY } = this.projection();

    const rp = this.prog?.rotary;
    // ---- Drehachse: rundes Rohteil als Drahtgitter statt Bett (beim Material zeigt die Grafikkarte das Teil) ----
    if (rp && this.prog && !(this.materialOn && this.material?.cyl)) {
      const b = this.prog.bounds;
      // Kegel: ganz zeichnen, nicht nur um die Bahnen
      const ext = rp.stock.shape === "cone" ? rp.stock.coneLen : 0;
      this.drawCylinder(rp.R, rp.stock, Math.min(rp.along === "y" ? b.minY : b.minX, ext ? 0 : Infinity), Math.max(rp.along === "y" ? b.maxY : b.maxX, ext), rp.along === "y");
    }
    // ---- Bett mit Raster ----
    ctx.lineWidth = 1;
    const step = this.gridStep();
    if (!rp) {
    ctx.strokeStyle = "rgba(255,255,255,0.05)";
    ctx.beginPath();
    for (let x = 0; x <= this.bedW + 1e-6; x += step) { ctx.moveTo(PX(x, 0), PY(x, 0, 0)); ctx.lineTo(PX(x, this.bedH), PY(x, this.bedH, 0)); }
    for (let y = 0; y <= this.bedH + 1e-6; y += step) { ctx.moveTo(PX(0, y), PY(0, y, 0)); ctx.lineTo(PX(this.bedW, y), PY(this.bedW, y, 0)); }
    ctx.stroke();
    ctx.strokeStyle = "rgba(255, 77, 77, 0.7)";
    ctx.beginPath();
    ctx.moveTo(PX(0, 0), PY(0, 0, 0)); ctx.lineTo(PX(this.bedW, 0), PY(this.bedW, 0, 0));
    ctx.lineTo(PX(this.bedW, this.bedH), PY(this.bedW, this.bedH, 0)); ctx.lineTo(PX(0, this.bedH), PY(0, this.bedH, 0));
    ctx.closePath(); ctx.stroke();
    }
    // ---- Sperrzonen: Umriss auf Z0 und auf Pratzenhöhe ----
    if (!rp && this.zones.length) {
      ctx.save();
      ctx.strokeStyle = "rgba(255, 77, 77, 0.9)";
      ctx.fillStyle = "rgba(255, 77, 77, 0.12)";
      for (const zn of this.zones) {
        ctx.setLineDash([]);
        ctx.beginPath();
        zn.pts.forEach((p, i) => { const sx = PX(p.x, p.y), sy = PY(p.x, p.y, zn.height); if (i) ctx.lineTo(sx, sy); else ctx.moveTo(sx, sy); });
        ctx.closePath(); ctx.fill(); ctx.stroke();
        ctx.setLineDash([4, 3]);
        ctx.beginPath();
        zn.pts.forEach((p, i) => { const sx = PX(p.x, p.y), sy = PY(p.x, p.y, 0); if (i) ctx.lineTo(sx, sy); else ctx.moveTo(sx, sy); });
        ctx.closePath(); ctx.stroke();
      }
      ctx.restore();
    }

    // Achsen am Nullpunkt
    const axLen = Math.max(10, step * 2);
    const axes: [string, number, number, number][] = [["#ff5757", axLen, 0, 0], ["#34d17b", 0, axLen, 0], ["#37a6ff", 0, 0, axLen]];
    ctx.lineWidth = 2;
    for (const [col, ax, ay, az] of axes) {
      ctx.strokeStyle = col; ctx.beginPath();
      ctx.moveTo(PX(0, 0), PY(0, 0, 0)); ctx.lineTo(PX(ax, ay), PY(ax, ay, az)); ctx.stroke();
    }

    const p = this.prog;
    if (!p || p.n === 0) return;

    // ---- Bahnen, sortiert nach Stil ----
    const zLo = p.cutMinZ, zHi = p.cutMaxZ;
    // Drehachse: Tiefe = Abstand zur Achse − R (nicht die Höhe im Bild)
    const depthOf = (i: number) => rp ? rp.depth[i] : Math.min(p.z0[i], p.z1[i]);
    const bucketOf = (z: number) => {
      if (zHi - zLo < 1e-6) return 2;
      const t = (zHi - z) / (zHi - zLo);
      return Math.max(0, Math.min(DEPTH_COLORS.length - 1, Math.floor(t * DEPTH_COLORS.length)));
    };
    const cur = this.curIdx < 0 ? (this.live ? -1 : p.n) : this.curIdx;
    const mat = this.materialOn ? this.drawMaterial() : false;
    if (layered && !mat) { this.again = true; return; }   // Grafikkarte geht nicht: noch einmal ohne Material zeichnen
    ctx = this.ctx;                                 // alles Weitere liegt über dem Material
    this.drawCtx = ctx;
    const pathView = {
      W, H, originX: W / 2 + this.panX, originY: H / 2 + this.panY, center: this.center,
      yaw: this.yaw, pitch: this.pitch, scale: s, cur, started: this.curIdx >= 0, showRapids: this.showRapids,
      depthColors: DEPTH_COLORS, rapidColor: RAPID_COLOR, travelColor: TRAVEL_COLOR
    };
    const rui = options.rust2d ? rustUiNow() : null;
    if (rui?.SimPaths && !this.rustGpu) this.rustGpu = new PathRendererRust(rui);
    const gpuImg = mat || !this.useGpu ? null
      : (rui?.SimPaths ? this.rustGpu!.render(p, pathView) : null) ?? this.gpu.render(p, pathView);
    // mit Rust liegt die Fläche der Bahnen (oder des Materials) als eigene Ebene zwischen unten und oben
    if (rustBg) this.rustMid = mat ? this.matGpu.canvas : gpuImg;
    else if (gpuImg) ctx.drawImage(gpuImg, 0, 0);
    const drawSet = (done: boolean) => {
      if (gpuImg || mat) return;
      const from = done ? 0 : Math.max(0, cur);
      const to = done ? Math.min(p.n, cur) : p.n;
      if (to <= from) return;
      const alpha = done ? 1 : (this.curIdx < 0 ? 0.9 : 0.28);
      // Eilgänge / Leerfahrten
      if (this.showRapids) {
        ctx.setLineDash([4, 4]);
        ctx.lineWidth = 1;
        for (const kind of [MOVE_RAPID, 2]) {
          ctx.strokeStyle = kind === MOVE_RAPID ? RAPID_COLOR : TRAVEL_COLOR;
          ctx.globalAlpha = alpha * 0.7;
          ctx.beginPath();
          for (let i = from; i < to; i++) {
            if (p.type[i] !== kind) continue;
            ctx.moveTo(PX(p.x0[i], p.y0[i]), PY(p.x0[i], p.y0[i], p.z0[i]));
            ctx.lineTo(PX(p.x1[i], p.y1[i]), PY(p.x1[i], p.y1[i], p.z1[i]));
          }
          ctx.stroke();
        }
        ctx.setLineDash([]);
      }
      // Schnitte nach Tiefe
      ctx.lineWidth = done ? 1.8 : 1.4;
      ctx.globalAlpha = alpha;
      for (let b = 0; b < DEPTH_COLORS.length; b++) {
        ctx.strokeStyle = DEPTH_COLORS[b];
        ctx.beginPath();
        let any = false;
        for (let i = from; i < to; i++) {
          if (p.type[i] !== MOVE_CUT) continue;
          if (bucketOf(depthOf(i)) !== b) continue;
          ctx.moveTo(PX(p.x0[i], p.y0[i]), PY(p.x0[i], p.y0[i], p.z0[i]));
          ctx.lineTo(PX(p.x1[i], p.y1[i]), PY(p.x1[i], p.y1[i], p.z1[i]));
          any = true;
        }
        if (any) ctx.stroke();
      }
      ctx.globalAlpha = 1;
    };
    drawSet(false);
    drawSet(true);

    // Aktuelle (halb gefahrene) Bewegung
    if (!mat && this.curIdx >= 0 && this.curIdx < p.n) {
      const i = this.curIdx;
      ctx.strokeStyle = p.type[i] === MOVE_CUT ? "#ffffff" : RAPID_COLOR;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(PX(p.x0[i], p.y0[i]), PY(p.x0[i], p.y0[i], p.z0[i]));
      ctx.lineTo(PX(this.tool.x, this.tool.y), PY(this.tool.x, this.tool.y, this.tool.z));
      ctx.stroke();
    }

    // Hervorgehobene Zeile (angeklickt in der Bahn oder in der G-Code-Liste)
    // (nicht beim drehenden Teil der Drehachse – die Bahn liegt dort nicht still)
    if (this.hiLine >= 0 && !(mat && this.material?.cyl)) {
      let lo = 0, hi = p.n;
      while (lo < hi) { const mid = (lo + hi) >> 1; if (p.line[mid] < this.hiLine) lo = mid + 1; else hi = mid; }
      if (lo < p.n && p.line[lo] === this.hiLine) {
        ctx.strokeStyle = HILITE_COLOR;
        ctx.lineWidth = 4;
        ctx.lineCap = "round";
        ctx.beginPath();
        for (let i = lo; i < p.n && p.line[i] === this.hiLine; i++) {
          ctx.moveTo(PX(p.x0[i], p.y0[i]), PY(p.x0[i], p.y0[i], p.z0[i]));
          ctx.lineTo(PX(p.x1[i], p.y1[i]), PY(p.x1[i], p.y1[i], p.z1[i]));
        }
        ctx.stroke();
        ctx.lineCap = "butt";
        // Startpunkt markieren (bei sehr kurzen Stücken sonst kaum zu sehen)
        ctx.fillStyle = HILITE_COLOR;
        ctx.beginPath(); ctx.arc(PX(p.x0[lo], p.y0[lo]), PY(p.x0[lo], p.y0[lo], p.z0[lo]), 3.5, 0, Math.PI * 2); ctx.fill();
      }
    }

    // ---- Werkzeug ---- (beim Material zeichnet es die Grafikkarte)
    if (!mat && this.curIdx >= 0) {
      const t = this.tool;
      const len = Math.max(8, 25 / Math.max(0.2, s)) ;
      const tx = PX(t.x, t.y), ty = PY(t.x, t.y, t.z), hx = PX(t.x, t.y), hy = PY(t.x, t.y, t.z + len);
      ctx.strokeStyle = "rgba(255,255,255,0.85)";
      ctx.lineWidth = 3;
      ctx.beginPath(); ctx.moveTo(tx, ty); ctx.lineTo(hx, hy); ctx.stroke();
      ctx.fillStyle = this.live ? "#34d17b" : "#ff4d4d";
      ctx.beginPath(); ctx.arc(tx, ty, 5, 0, Math.PI * 2); ctx.fill();
      ctx.strokeStyle = "#0e0e12"; ctx.lineWidth = 1.5; ctx.stroke();
      // Schatten auf dem Bett (Hilfe für die Tiefe)
      if (this.pitch > 0.05) {
        ctx.strokeStyle = "rgba(255,255,255,0.25)";
        ctx.setLineDash([2, 3]); ctx.lineWidth = 1;
        ctx.beginPath(); ctx.moveTo(tx, ty); ctx.lineTo(PX(t.x, t.y), PY(t.x, t.y, 0)); ctx.stroke();
        ctx.setLineDash([]);
      }
    }
  }

  /** Schalter „Rust“: Material zeichnet Rust (simCarveGlRust.ts), sonst wie bisher – beim Wechsel ein frischer Zeichner
   *  (der alte hat den geänderten Ausschnitt schon abgeholt) auf derselben Stelle im Fenster */
  private pickMat() {
    const rui = options.rust2d && !this.matRustFailed ? rustUiNow() : null;
    const wantRust = !!rui?.SimMaterial;
    if (wantRust === this.matGpu instanceof MaterialRendererRust) return;
    const old = this.matGpu;
    const next = wantRust ? new MaterialRendererRust(rui) : new MaterialRenderer();
    next.canvas.style.cssText = old.canvas.style.cssText;
    if (old.canvas.parentElement) old.canvas.replaceWith(next.canvas);
    old.dispose();
    this.matGpu = next;
  }

  /** Rohteil mit Fräser über die Grafikkarte; false = geht nicht (dann Bahnen wie bisher) */
  private drawMaterial(): boolean {
    const m = this.material!;
    this.pickMat();
    this.matGpu.onReady ??= () => this.invalidate();
    const W = this.canvas.width, H = this.canvas.height;
    const at = Math.max(0, Math.min(m.program.n - 1, this.curIdx));
    const img = this.matGpu.render(m, {
      W, H, originX: W / 2 + this.panX, originY: H / 2 + this.panY, center: this.center,
      yaw: this.yaw, pitch: this.pitch, scale: this.scale, look: this.materialLook,
      env: this.showMachine ? { bedW: this.bedW, bedH: this.bedH, zones: this.zones, rollerDia: this.rollerDia } : null,
      tool: this.curIdx >= 0 ? {
        ...this.tool, kind: m.kind, geom: m.toolOf(at), holder: m.holderOf(at),
        on: this.curIdx < m.program.n && m.program.type[this.curIdx] === MOVE_CUT,
        spin: performance.now() - this.movedAt < 200 && this.curIdx < m.program.n && m.program.type[this.curIdx] !== MOVE_TRAVEL
      } : null
    });
    if (!img && this.matGpu instanceof MaterialRendererRust) { this.matRustFailed = true; this.pickMat(); return this.drawMaterial(); }
    if (!img) { this.materialFailed = true; this.onChange(); return false; }
    return true;
  }

  private gridStep(): number {
    const pxPerMm = this.scale;
    for (const st of [1, 5, 10, 20, 50, 100, 200, 500]) if (st * pxPerMm >= 18) return st;
    return 1000;
  }

  /** Farbskala für die Legende */
  static depthColors() { return DEPTH_COLORS; }
}
