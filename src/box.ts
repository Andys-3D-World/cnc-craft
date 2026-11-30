/**
 * BOX-GENERATOR (wie boxes.py): Kiste mit Fingerzinken zum Lasern oder Fräsen
 *
 * Die Platten rechnet nur noch Rust (src-tauri/src/boxgen.rs – in der App und im Fenster als WebAssembly, boxGen.ts über
 * dialogCalc). Hier bleiben die Arten, Maße für den Dialog und die Bausteine, die Vogelhaus, Trennwand und Formen-Box
 * im Fenster noch brauchen. So baut Rust die Kiste:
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
 * Alle Maße in mm. Nur die Geometrie (Fenster: editor/boxGen.ts) – keine Abhängigkeiten zur Oberfläche (Tests: `npm test`).
 */
import { offsetPolygon } from "./polyOffset.ts";
import { concaveCorners, type XY } from "./joints.ts";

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
/** Auswahlliste im Fenster: Arten nach Gruppen (jede Art genau einmal) */
export const BOX_GROUPS: Record<string, BoxType[]> = {
  plain: ["closed", "open", "handle", "planter", "scoop"],
  lids: ["lidbox", "pulltop", "slide", "hingetop", "hingeduo"],
  inside: ["tray", "traylid", "jewel", "drawer", "cabinet", "shelf", "slidebook"],
  round: ["flex", "flexcup", "hex"],
  special: ["lantern", "coin", "tissue", "bird", "dice", "money"],
};
/** Arten mit Deckel aus Fingerzinken (sechs Platten) */
export const LIDDED: BoxType[] = ["closed", "lantern", "coin", "tissue", "bird"];
/** Arten mit Klappdeckel: Der Deckel liegt eine Materialstärke unter der Oberkante der Wände */
const HINGED: BoxType[] = ["hingetop", "hingeduo", "jewel"];
const moneyRim = (t: number) => Math.max(6, 2 * t);
export const isFlex = (ty?: BoxType) => ty === "flex" || ty === "flexcup";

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
const EX: V3 = [1, 0, 0], EY: V3 = [0, 1, 0], EZ: V3 = [0, 0, 1];
export const flat = (x: number, y: number, z: number): Place => ({ o: [x, y, z], u: EX, v: EY, n: EZ });       // liegend
export const across = (x: number, y: number, z: number): Place => ({ o: [x, y, z], u: EX, v: EZ, n: EY });     // stehend, parallel zur Front
export const along = (x: number, y: number, z: number): Place => ({ o: [x, y, z], u: EY, v: EZ, n: EX });      // stehend, parallel zur Seite
/** Außenmaße (W × D × H) aus den eingegebenen Maßen – je nach Art kommen die Wände anders dazu */
export function outerSize(o: BoxOptions): { W: number; D: number; H: number } {
  const t = Math.max(0.1, o.t), type = o.type || (o.lid ? "closed" : "open");
  if (type === "hex") return hexSize(o);
  if (type === "money") { const m = moneyRim(t); return o.inner ? { W: o.w + 2 * m, D: 3 * t, H: o.h + m } : { W: o.w, D: 3 * t, H: o.h }; }
  if (!o.inner) return { W: o.w, D: o.d, H: o.h };
  if (HINGED.includes(type)) return { W: o.w + 2 * t, D: o.d + 2 * t, H: o.h + 3 * t }; // Boden, Deckel und der Rand darüber
  if (type === "shelf" || type === "cabinet" || type === "slidebook") return { W: o.w + 2 * t, D: o.d + t, H: o.h + 2 * t }; // vorne offen, Rückwand hinten
  return { W: o.w + 2 * t, D: o.d + 2 * t, H: o.h + (LIDDED.includes(type) ? 2 : 1) * t };
}

type Pt2 = { x: number; y: number };
/** Kreis als Vieleck (Mitte cx, cy) */
export const circle = (cx: number, cy: number, r: number, n = 64): Pt2[] =>
  Array.from({ length: n }, (_, i) => ({ x: cx + r * Math.cos((2 * Math.PI * i) / n), y: cy + r * Math.sin((2 * Math.PI * i) / n) }));
export type Seg = { a: number; b: number; out: boolean };

/** Abschnitte einer Kante (Länge L): Ecken [0,t] und [L-t,L] gehören `corner`; dazwischen k ungerade Teile */
export function profile(L: number, t: number, finger: number, corner: boolean, odd: boolean, fingers = true): Seg[] {
  const segs: Seg[] = [];
  const Li = L - 2 * t;
  if (Li <= 0) return [{ a: 0, b: L, out: corner }];
  segs.push({ a: 0, b: t, out: corner });
  if (!fingers) segs.push({ a: t, b: L - t, out: true });
  else {
    let k = Math.max(1, 2 * Math.floor(Li / Math.max(0.1, finger) / 2) + 1);
    if (k < 3 && Li >= 3 * Math.max(0.5, t)) k = 3;
    const s = Li / k;
    for (let i = 0; i < k; i++) segs.push({ a: t + i * s, b: t + (i + 1) * s, out: (i % 2 === 1) === odd });
  }
  segs.push({ a: L - t, b: L, out: corner });
  return merge(segs);
}

/**
 * Umriss einer Platte W × H aus vier Kanten-Profilen (Achse aufsteigend): unten/oben entlang x, links/rechts entlang y.
 * „out“ = auf der Außenlinie, sonst um t nach innen.
 */
export function outline(W: number, H: number, t: number, bottom: Seg[], right: Seg[], top: Seg[], left: Seg[]) {
  const pts: { x: number; y: number }[] = [];
  const add = (x: number, y: number) => {
    const l = pts[pts.length - 1];
    if (!l || Math.abs(l.x - x) > 1e-9 || Math.abs(l.y - y) > 1e-9) pts.push({ x, y });
  };
  // An einer Ecke beginnt eine Kante dort, wo die Nachbarkante liegt (Ecke frei → um t eingerückt)
  const dep = (g: Seg) => (g.out ? 0 : t);
  const clip = (segs: Seg[], lo: number, hi: number) =>
    segs.map(g => ({ ...g, a: Math.max(g.a, lo), b: Math.min(g.b, hi) })).filter(g => g.b - g.a > 1e-9);
  const B = clip(bottom, dep(left[0]), W - dep(right[0]));
  const R = clip(right, dep(bottom[bottom.length - 1]), H - dep(top[top.length - 1]));
  const T = clip(top, dep(left[left.length - 1]), W - dep(right[right.length - 1]));
  const Lf = clip(left, dep(bottom[0]), H - dep(top[0]));
  // feste Eckpunkte: (0,0) wenn der Platte die Ecke gehört, sonst (t,t) – sonst würde die Ecke schräg abgeschnitten
  add(dep(left[0]), dep(bottom[0]));
  for (const g of B) { const y = g.out ? 0 : t; add(g.a, y); add(g.b, y); }
  add(W - dep(right[0]), dep(bottom[bottom.length - 1]));
  for (const g of R) { const x = g.out ? W : W - t; add(x, g.a); add(x, g.b); }
  add(W - dep(right[right.length - 1]), H - dep(top[top.length - 1]));
  for (const g of [...T].reverse()) { const y = g.out ? H : H - t; add(g.b, y); add(g.a, y); }
  add(dep(left[left.length - 1]), H - dep(top[0]));
  for (const g of [...Lf].reverse()) { const x = g.out ? 0 : t; add(x, g.b); add(x, g.a); }
  // erster == letzter Punkt? weg damit; dann Punkte auf einer Geraden entfernen
  if (pts.length > 1 && Math.abs(pts[0].x - pts[pts.length - 1].x) < 1e-9 && Math.abs(pts[0].y - pts[pts.length - 1].y) < 1e-9) pts.pop();
  const out: { x: number; y: number }[] = [];
  for (let i = 0; i < pts.length; i++) {
    const a = pts[(i - 1 + pts.length) % pts.length], p = pts[i], b = pts[(i + 1) % pts.length];
    const cross = (p.x - a.x) * (b.y - p.y) - (p.y - a.y) * (b.x - p.x);
    if (Math.abs(cross) > 1e-9) out.push(p);
  }
  return out;
}

/**
 * Für alle Platten-Generatoren: erst Dogbones (Fräser Ø tool, 0 = keine; Platten mit Biegeschnitten nur für den Laser, also ohne),
 * dann Schnittspalt: Umriss um kerf/2 nach außen, Löcher um kerf/2 nach innen (enger); offene Schnitte bleiben.
 */
export function finishPanels(panels: Panel[], kerf: number, tool: number): Panel[] {
  if (tool > 0) for (const p of panels) if (!p.lines?.length) dogboneInto(p, tool / 2);
  if (kerf > 0) for (const p of panels) {
    const loops = offsetPolygon(p.pts, kerf / 2, 0.005);
    if (loops.length) p.pts = loops[0];
    if (p.holes) p.holes = p.holes.map(hl => offsetPolygon(hl, -kerf / 2, 0.005)[0]).filter(Boolean);
  }
  return panels;
}

/**
 * Dogbones direkt in die Punktliste (ohne Flächen-Rechnung, die bei vielen Schlitzen scheitern kann): Die Innenecke wird durch
 * einen Kreisbogen mit Fräser-Radius ersetzt, der genau bis in die Ecke reicht. Passt der Bogen nicht auf die Kante, bleibt die Ecke.
 */
function dogboneRing(l: Pt2[], r: number, hole: boolean): Pt2[] {
  const ring = l.map(a => [a.x, a.y] as XY);
  const corners = new Map(concaveCorners([...ring, ring[0]], hole, 30).map(c => [c.p, c]));
  const out: Pt2[] = [];
  ring.forEach((q, i) => {
    const c = corners.get(q);
    if (!c) { out.push(l[i]); return; }
    const a = l[(i - 1 + l.length) % l.length], b = l[(i + 1) % l.length];
    const bx = c.e1[0] + c.e2[0], by = c.e1[1] + c.e2[1], m = Math.hypot(bx, by) || 1;
    const d = r * m;  // Abstand von der Ecke, in dem der Kreis die Kanten schneidet (2 r cos α, |e1 + e2| = 2 cos α)
    if (d > 0.49 * Math.min(Math.hypot(a.x - q[0], a.y - q[1]), Math.hypot(b.x - q[0], b.y - q[1]))) { out.push(l[i]); return; }
    const cx = q[0] + (bx / m) * r, cy = q[1] + (by / m) * r;
    const a0 = Math.atan2(q[1] + c.e1[1] * d - cy, q[0] + c.e1[0] * d - cx), a1 = Math.atan2(q[1] + c.e2[1] * d - cy, q[0] + c.e2[0] * d - cx);
    // der lange Weg außen herum, nicht durch die Ecke
    const toCorner = Math.atan2(q[1] - cy, q[0] - cx), norm = (x: number) => ((x % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
    let sweep = norm(a1 - a0);
    if (norm(toCorner - a0) < sweep) sweep -= 2 * Math.PI;
    const n = Math.max(6, Math.ceil(Math.abs(sweep) / 0.35));
    for (let k = 0; k <= n; k++) { const an = a0 + (sweep * k) / n; out.push({ x: cx + r * Math.cos(an), y: cy + r * Math.sin(an) }); }
  });
  return out;
}
function dogboneInto(p: Panel, r: number) {
  p.pts = dogboneRing(p.pts, r + 0.02, false);
  if (p.holes) p.holes = p.holes.map(h => dogboneRing(h, r + 0.02, true));
}

/** Zusammenhängende Abschnitte gleicher Art zusammenfassen */
export function merge(segs: Seg[]): Seg[] {
  const m: Seg[] = [];
  for (const g of segs) { const last = m[m.length - 1]; if (last && last.out === g.out) last.b = g.b; else m.push({ ...g }); }
  return m;
}

/** Zapfen auf einer geraden Strecke der Länge L: ungerade Teilung, jeder zweite Abschnitt ist ein Zapfen */
export function tabsOn(L: number, t: number, finger: number): [number, number][] {
  if (L < 3 * t) return [];
  let k = Math.max(1, 2 * Math.floor(L / Math.max(0.5, finger) / 2) + 1);
  if (k < 3) k = 3;
  const s = L / k, out: [number, number][] = [];
  for (let i = 1; i < k; i += 2) out.push([i * s, (i + 1) * s]);
  return out;
}

/**
 * Biegescharnier auf der Strecke x = from … from + span, Wandstreifen von y = y0 bis y0 + H:
 * abwechselnd Reihe A (2 Schnitte) und Reihe B (3 Schnitte, versetzt, bis an die Kanten)
 */
export function flexCuts(from: number, span: number, y0: number, H: number, t: number): Pt2[][] {
  const lines: Pt2[][] = [];
  const g = Math.max(2, t);                               // Stege zwischen den Schnitten
  const step = Math.min(2.5, Math.max(1, t * 0.5));       // Abstand der Schnitt-Reihen
  const cut = (x: number, a: number, b: number) => { if (b - a > 1) lines.push([{ x, y: y0 + a }, { x, y: y0 + b }]); };
  const n = Math.max(2, Math.round(span / step));
  for (let j = 0; j < n; j++) {
    const x = from + ((j + 0.5) * span) / n;
    if (j % 2 === 0) { cut(x, g, H / 2 - g / 2); cut(x, H / 2 + g / 2, H - g); }
    else { cut(x, 0, H / 4 - g / 2); cut(x, H / 4 + g / 2, (3 * H) / 4 - g / 2); cut(x, (3 * H) / 4 + g / 2, H); }
  }
  return lines;
}

/**
 * Würfelturm: Ausgang unten in der Front, drei schräge Rampen (20–35°) zwischen den Seitenwänden.
 * Oben fällt der Würfel auf Rampe 1 (hinten hoch), rollt nach vorne auf Rampe 2 (vorne hoch), dann auf die
 * untere Rampe, die über die ganze Tiefe bis zum Ausgang führt. Jede Rampe hat links/rechts Zapfen, die in
 * schräge Schlitze der Seitenwände greifen (beide Seitenwände gleich, x = 0 ist vorne).
 * Passt die oberste Rampe nicht mehr hinein, bleibt sie weg (mindestens zwei Rampen, sonst „zu klein“).
 */
/**
 * Würfelturm: Höhen der Rampen-Mittellinien (Rampe 3 unten … Rampe 1 oben) bei Innentiefe Di und Außenhöhe H.
 * Am liebsten 35° steil; ist der Turm dafür zu niedrig, werden die Rampen flacher (bis 20°, flacher rollen Würfel
 * schlecht). Drei Rampen, wenn sie mit mindestens 20° hineinpassen, sonst zwei.
 */
const DICE_TAN_MAX = Math.tan((35 * Math.PI) / 180), DICE_TAN_MIN = Math.tan((20 * Math.PI) / 180);
function diceLevels(t: number, Di: number, H: number) {
  const k = 0.6, G = 26 + t;                                         // Fallhöhe zwischen zwei Rampen (Würfel bis ~20 mm)
  const ze = 2 * t + 1;                                              // Unterkante Ausgang, knapp über dem Boden
  const z3lo = ze - t / 2;
  // Steigung, bei der Rampe 1 (oben) bzw. Rampe 2 gerade noch hineinpasst (Platz über Rampe 1: t + 15 mm)
  const tan3 = (H - t - 15 - z3lo - 2 * G) / ((4 * k - 1) * Di), tan2 = (H - t / 2 - 2 - z3lo - G) / (2 * k * Di);
  const tan = tan3 >= DICE_TAN_MIN ? Math.min(tan3, DICE_TAN_MAX) : Math.max(DICE_TAN_MIN, Math.min(tan2, DICE_TAN_MAX));
  const z3hi = z3lo + Di * tan;
  const z2lo = z3lo + k * Di * tan + G, z2hi = z2lo + k * Di * tan;
  const z1lo = z2hi - (1 - k) * Di * tan + G, z1hi = z1lo + k * Di * tan;
  return { k, ze, z3lo, z3hi, z2lo, z2hi, z1lo, z1hi, deg: (Math.atan(tan) * 180) / Math.PI };
}
/** Würfelturm: so hoch muss er außen mindestens sein, damit zwei Rampen (20°) hineinpassen (mm, aufgerundet) */
export function diceMinHeight(o: BoxOptions): number {
  const t = Math.max(0.1, o.t), Di = outerSize({ ...o, type: "dice" }).D - 2 * t;
  return Math.ceil(t / 2 + 2 + (2 * t + 1 - t / 2) + 2 * 0.6 * Di * DICE_TAN_MIN + 26 + t);
}
/** Würfelturm: Neigung der Rampen in Grad (für die Anzeige) */
export function diceAngle(o: BoxOptions): number {
  const t = Math.max(0.1, o.t), { D, H } = outerSize({ ...o, type: "dice" });
  return diceLevels(t, D - 2 * t, H).deg;
}

/** Ecken eines regelmäßigen Vielecks mit Abstand ap (Mitte → Seitenmitte); Seite 0 zeigt nach rechts (+x) */
function polyVerts(cx: number, cy: number, ap: number, n: number): Pt2[] {
  const R = ap / Math.cos(Math.PI / n);
  return Array.from({ length: n }, (_, i) => { const a = ((2 * i - 1) * Math.PI) / n; return { x: cx + R * Math.cos(a), y: cy + R * Math.sin(a) }; });
}

/** Vieleck-Kiste: Abstände Mitte → Plattenrand (A), → Außenseite der Wände (a), → Innenseite (ai); Wandhöhe Hw */
function hexDims(o: BoxOptions) {
  const t = Math.max(0.1, o.t), n = Math.max(3, Math.min(12, Math.round(o.sides ?? 6)));
  const A = o.inner ? o.w / 2 + 2 * t : o.w / 2, a = A - t, ai = a - t;
  const Hw = o.inner ? o.h : o.h - 2 * t;
  return { t, n, A, a, ai, Hw };
}
function hexSize(o: BoxOptions): { W: number; D: number; H: number } {
  const { t, n, A, Hw } = hexDims(o), v = polyVerts(0, 0, A, n);
  const ext = (k: "x" | "y") => Math.max(...v.map(q => q[k])) - Math.min(...v.map(q => q[k]));
  return { W: ext("x"), D: ext("y"), H: Hw + 2 * t };
}

// Kleine Maße für die Tests und den Dialog (die Platten selbst rechnet Rust, boxgen.rs)

/**
 * Klappdeckel: Achse in der Mitte der Deckelplatte, Abstand a von der Kante zur Wand. Beim Schwenken läuft die Deckel-Ecke auf einem
 * Kreis mit Radius reach – die Luft zur Wand (gap) muss größer sein als reach - a, sonst klemmt der Deckel.
 */
export function hingeAxis(t: number) {
  const a = 2.5 * t, reach = Math.hypot(a, t / 2);
  return { a, reach, gap: Math.max(0.3, reach - a + 0.15), earW: 0.8 * t };
}

/** Bohrung für den Deckel-Zapfen: Die Ecken des (eckigen) Zapfens müssen frei drehen – auch nach dem Schnittspalt */
export function hingeHoleD(t: number, kerf: number): number {
  return Math.hypot(t, hingeAxis(t).earW + kerf) + 0.3 + kerf;
}

/** Schubladenschrank: Fächer und Schubladen (Maße je Schublade außen, ohne Blende) */
export function cabinetDrawer(o: BoxOptions): { n: number; w: number; d: number; h: number } {
  const t = Math.max(0.1, o.t), c = 1, n = Math.max(0, Math.min(20, Math.round(o.shelves ?? 2)));
  const { W, D, H } = outerSize({ ...o, type: "cabinet" });
  // Regalbretter stehen gleichmäßig verteilt (Mitte bei (H - 2t)·(i+1)/(n+1)) → lichte Fachhöhe
  const ch = (H - 2 * t) / (n + 1) - t;
  return { n: n + 1, w: W - 2 * t - 2 * c, d: D - t - t - c, h: ch - c };
}
