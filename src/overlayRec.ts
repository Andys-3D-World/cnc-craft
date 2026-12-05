/**
 * ÜBERLAGERUNG FÜR RUST (Schalter „Rust“): nimmt die Zeichen-Befehle der Überlagerung auf – Auswahlrahmen, Griffe,
 * Fangpunkte, Zeichen-Vorschau, Maße, Zweiseitig fräsen, Teilen, Neu einlesen, Plotter-Weg, Statuszeile – statt sie auf
 * die Fläche des Fensters zu malen. Die bisherigen Zeichen-Funktionen laufen unverändert gegen diese Aufnahme; Rust
 * (src-ui/overlay.rs) baut daraus Wege, Striche, Flächen und Texte und zeichnet sie über die Grafikkarte.
 * Nur die Teile von CanvasRenderingContext2D, die diese Funktionen brauchen. Nur Anzeige.
 */

/** Befehle (gleiche Nummern wie src-ui/overlay.rs) */
const BEGIN = 1, MOVE = 2, LINE = 3, CLOSE = 4, ARC = 5, ELLIPSE = 6, RECT = 7, RRECT = 8, MATRIX = 10;
const STROKE = 20, FILL = 21, TEXT = 22, FILL_RECT = 23, STROKE_RECT = 24;

interface RecState {
  fill: string; stroke: string; lw: number; cap: CanvasLineCap; join: CanvasLineJoin; dash: number[]; alpha: number;
  font: string; align: CanvasTextAlign; base: CanvasTextBaseline; m: number[];
}

/** Farbe so, wie das Fenster sie versteht (Namen, hsl …) als #rrggbb oder rgba(…) – das liest Rust */
const colors = new Map<string, string>();
let probe: CanvasRenderingContext2D | null | undefined;
function color(v: unknown, old: string): string {
  if (typeof v !== "string") return old;
  let c = colors.get(v);
  if (c === undefined) {
    if (probe === undefined) probe = document.createElement("canvas").getContext("2d");
    if (!probe) return v;
    probe.fillStyle = "#000";
    probe.fillStyle = v;
    c = String(probe.fillStyle);
    if (colors.size > 500) colors.clear();
    colors.set(v, c);
  }
  return c;
}

export class OverlayRec {
  nums: number[] = [];
  strs: string[] = [];
  private ids = new Map<string, number>();
  private st: RecState = { fill: "#000", stroke: "#000", lw: 1, cap: "butt", join: "miter", dash: [], alpha: 1, font: "10px sans-serif", align: "start", base: "alphabetic", m: [1, 0, 0, 1, 0, 0] };
  private stack: RecState[] = [];
  /** zuletzt an Rust gegebene Lage-Matrix */
  private sent = "1,0,0,1,0,0";
  private meas: CanvasRenderingContext2D | null = null;

  private str(s: string): number {
    let i = this.ids.get(s);
    if (i === undefined) { i = this.strs.length; this.strs.push(s.replace(/\u0001/g, " ")); this.ids.set(s, i); }
    return i;
  }
  private matrix() {
    const k = this.st.m.join(",");
    if (k !== this.sent) { this.nums.push(MATRIX, ...this.st.m); this.sent = k; }
  }
  private ok(...v: number[]) { return v.every(Number.isFinite); }

  // ---- Zustand ----
  save() { this.stack.push({ ...this.st, dash: [...this.st.dash], m: [...this.st.m] }); }
  restore() { const s = this.stack.pop(); if (s) this.st = s; }
  get fillStyle(): any { return this.st.fill; }
  set fillStyle(v: any) { this.st.fill = color(v, this.st.fill); }
  get strokeStyle(): any { return this.st.stroke; }
  set strokeStyle(v: any) { this.st.stroke = color(v, this.st.stroke); }
  get lineWidth() { return this.st.lw; }
  set lineWidth(v: number) { if (Number.isFinite(v) && v > 0) this.st.lw = v; }
  get lineCap() { return this.st.cap; }
  set lineCap(v: CanvasLineCap) { this.st.cap = v; }
  get lineJoin() { return this.st.join; }
  set lineJoin(v: CanvasLineJoin) { this.st.join = v; }
  get globalAlpha() { return this.st.alpha; }
  set globalAlpha(v: number) { if (Number.isFinite(v) && v >= 0 && v <= 1) this.st.alpha = v; }
  get font() { return this.st.font; }
  set font(v: string) { this.st.font = v; }
  get textAlign() { return this.st.align; }
  set textAlign(v: CanvasTextAlign) { this.st.align = v; }
  get textBaseline() { return this.st.base; }
  set textBaseline(v: CanvasTextBaseline) { this.st.base = v; }
  setLineDash(d: number[]) { if (d.every(x => Number.isFinite(x) && x >= 0)) this.st.dash = [...d]; }
  getLineDash() { return [...this.st.dash]; }

  // ---- Lage ----
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number) { this.st.m = [a, b, c, d, e, f]; }
  resetTransform() { this.st.m = [1, 0, 0, 1, 0, 0]; }
  transform(a: number, b: number, c: number, d: number, e: number, f: number) {
    const [A, B, C, D, E, F] = this.st.m;
    this.st.m = [A * a + C * b, B * a + D * b, A * c + C * d, B * c + D * d, A * e + C * f + E, B * e + D * f + F];
  }
  translate(x: number, y: number) { this.transform(1, 0, 0, 1, x, y); }
  rotate(a: number) { const c = Math.cos(a), s = Math.sin(a); this.transform(c, s, -s, c, 0, 0); }
  scale(x: number, y: number) { this.transform(x, 0, 0, y, 0, 0); }

  // ---- Wege (die Lage gilt beim Anlegen, wie im Fenster) ----
  /** Löschen: eine Aufnahme beginnt auf einer leeren Fläche – nur am Anfang eines Bildes richtig (danach: nichts) */
  clearRect(_x: number, _y: number, _w: number, _h: number) { /* leer */ }
  beginPath() { this.nums.push(BEGIN); }
  moveTo(x: number, y: number) { if (this.ok(x, y)) { this.matrix(); this.nums.push(MOVE, x, y); } }
  lineTo(x: number, y: number) { if (this.ok(x, y)) { this.matrix(); this.nums.push(LINE, x, y); } }
  closePath() { this.nums.push(CLOSE); }
  arc(x: number, y: number, r: number, a0: number, a1: number, ccw = false) {
    if (this.ok(x, y, r, a0, a1)) { this.matrix(); this.nums.push(ARC, x, y, r, a0, a1, ccw ? 1 : 0); }
  }
  ellipse(x: number, y: number, rx: number, ry: number, rot: number, a0: number, a1: number, ccw = false) {
    if (this.ok(x, y, rx, ry, rot, a0, a1)) { this.matrix(); this.nums.push(ELLIPSE, x, y, rx, ry, rot, a0, a1, ccw ? 1 : 0); }
  }
  rect(x: number, y: number, w: number, h: number) { if (this.ok(x, y, w, h)) { this.matrix(); this.nums.push(RECT, x, y, w, h); } }
  roundRect(x: number, y: number, w: number, h: number, r: number | DOMPointInit | (number | DOMPointInit)[] = 0) {
    const first = Array.isArray(r) ? r[0] : r;
    const rr = typeof first === "number" ? first : Number(first?.x ?? 0);
    if (this.ok(x, y, w, h, rr)) { this.matrix(); this.nums.push(RRECT, x, y, w, h, rr); }
  }

  // ---- Malen ----
  private strokeArgs() {
    const cap = this.st.cap === "round" ? 1 : this.st.cap === "square" ? 2 : 0;
    return [this.str(this.st.stroke), this.st.alpha, this.st.lw, cap, this.st.dash.length, ...this.st.dash];
  }
  stroke() { this.nums.push(STROKE, ...this.strokeArgs()); }
  fill(rule?: CanvasFillRule) { this.nums.push(FILL, this.str(this.st.fill), this.st.alpha, rule === "evenodd" ? 1 : 0); }
  fillRect(x: number, y: number, w: number, h: number) {
    if (this.ok(x, y, w, h)) { this.matrix(); this.nums.push(FILL_RECT, x, y, w, h, this.str(this.st.fill), this.st.alpha, 0); }
  }
  strokeRect(x: number, y: number, w: number, h: number) {
    if (this.ok(x, y, w, h)) { this.matrix(); this.nums.push(STROKE_RECT, x, y, w, h, ...this.strokeArgs()); }
  }
  fillText(text: string, x: number, y: number) {
    if (!this.ok(x, y) || !text) return;
    this.matrix();
    const a = this.st.align, align = a === "center" ? 0 : a === "right" || a === "end" ? 1 : -1;
    const b = this.st.base, base = b === "top" || b === "hanging" ? 1 : b === "middle" ? 2 : b === "bottom" || b === "ideographic" ? 3 : 0;
    this.nums.push(TEXT, this.str(String(text)), this.str(this.st.font), this.str(this.st.fill), this.st.alpha, x, y, align, base);
  }
  /** Breite wie im Fenster (gleiche Schrift auf einer kleinen Mess-Fläche) */
  measureText(text: string): TextMetrics {
    if (!this.meas) this.meas = document.createElement("canvas").getContext("2d");
    if (!this.meas) return { width: 0 } as TextMetrics;
    this.meas.font = this.st.font;
    return this.meas.measureText(text);
  }

  /** neu anfangen (je Bild) */
  reset() {
    this.nums = []; this.strs = []; this.ids.clear(); this.stack = []; this.sent = "1,0,0,1,0,0";
    this.st = { fill: "#000", stroke: "#000", lw: 1, cap: "butt", join: "miter", dash: [], alpha: 1, font: "10px sans-serif", align: "start", base: "alphabetic", m: [1, 0, 0, 1, 0, 0] };
  }
}
