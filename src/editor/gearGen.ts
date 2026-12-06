/**
 * ZAHNRAD-GENERATOR – Fenster (Generatoren): Stirnrad, Zahnstange, Zahnriemenscheibe oder Kettenrad.
 * Stirnrad: Zähnezahl, Modul, Eingriffswinkel, Spiel, Profilverschiebung, auf Wunsch Gegenrad.
 * Zahnstange: gleiche Verzahnung, Zahl der Zähne, Rückenhöhe, auf Wunsch Ritzel. Riemenscheibe: Profil (GT2, HTD, T5),
 * Bordscheiben. Kettenrad: Kettengröße (ISO 606). Räder bekommen Bohrung (rund, Passfedernut, D-Welle) und
 * Erleichterungslöcher. Vorschau zeigt Paare im Eingriff, „Aufs Bett“ legt die Teile nebeneinander (je eine Gruppe).
 * Geometrie: gear.ts (Stirnrad, Bohrung) und drives.ts (Zahnstange, Riemenscheibe, Kettenrad).
 */
import { icon } from "../ui/icons";
import { loadSettings, saveSettings, editContext } from "./genRun";
import type { MultiPolygon } from "polygon-clipping";
import { app, bedSizeMm } from "./editorState";
import { MM_TO_PIXEL, newId } from "../shapeTransform";
import { toShapes } from "./shapeOps";
import { getLayers } from "../laserLayers";
import { getMachineMode } from "../machineMode";
import { toolForShape } from "../toolLibrary";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { type GearFacts, type GearGenOptions, type GearKind } from "../gearFacts";
import { keyFor, BORE_KINDS, type XY } from "../gear";
import { BELTS, BELT_PROFILES, CHAINS } from "../drives";

type Kind = GearKind;
const KINDS: Kind[] = ["spur", "rack", "pulley", "sprocket"];
type Opts = GearGenOptions;

const KEY = "cnc_craft_gear";
const DEF: Opts = { kind: "spur", teeth: 20, module: 2, pressureAngle: 20, backlash: 0.1, shift: 0, bore: "round", boreD: 8,
  keyAuto: true, keyW: 3, keyDepth: 1.4, flat: 4.5, holes: 0, pair: false, teeth2: 40, rackBack: 6, belt: "gt2", flanges: false, chain: "08B" };
const NUMS = ["teeth", "module", "pressureAngle", "backlash", "shift", "boreD", "keyW", "keyDepth", "flat", "holes", "teeth2", "rackBack"] as const;

function load(): Opts {
  try {
    const s = JSON.parse(loadSettings(KEY) || "{}");
    const o: Opts = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k]))) o[k] = Number(s[k]);
    for (const k of ["keyAuto", "pair", "flanges"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    if (BORE_KINDS.includes(s.bore)) o.bore = s.bore;
    if (KINDS.includes(s.kind)) o.kind = s.kind;
    if (BELT_PROFILES.includes(s.belt)) o.belt = s.belt;
    if (CHAINS.some(c => c.id === s.chain)) o.chain = s.chain;
    return o;
  } catch { return { ...DEF }; }
}

const f = (v: number, n = 2) => String(Number(v.toFixed(n)));

/** ein fertiges Teil: Fläche um die eigene Mitte, Lage in der Vorschau (im Eingriff) */
interface Part { area: MultiPolygon; at: XY; label: string }
interface Built { parts: Part[]; info: string[]; warn: string[]; minGap: number; din: ReturnType<typeof keyFor> }

const bbox = (m: MultiPolygon, at: XY = [0, 0]) => {
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const poly of m) for (const [x, y] of poly[0]) { x0 = Math.min(x0, x + at[0]); x1 = Math.max(x1, x + at[0]); y0 = Math.min(y0, y + at[1]); y1 = Math.max(y1, y + at[1]); }
  return { x0, y0, x1, y1 };
};

/** Texte zu den Zahlen eines Laufs (Info, Hinweise, Teilenamen) – die Zahlen rechnet Rust */
function withTexts(o: Opts, fx: GearFacts): Built {
  const din = o.bore === "key" && o.keyAuto ? keyFor(o.boreD) : null;
  const info: string[] = [], warn: string[] = [], labels: string[] = [];
  const keyInfo = () => { if (fx.key) info.push(t("gear.keyInfo", { b: f(fx.key.b), t2: f(fx.key.t2) }) + (din ? " " + t("gear.keyNote", { h: f(din.h) }) : "")); };
  /** Nut, Bohrung zu nah am Fuß, keine Erleichterungslöcher – bei Ritzel, Riemenscheibe und Kettenrad */
  const wheelNotes = () => { keyInfo(); if (fx.boreTooClose) warn.push(t("gear.warnBore")); if (fx.holesMissing) warn.push(t("gear.warnHoles")); };
  if (fx.spur) {
    const s = fx.spur, g1 = s.dims[0];
    info.push(t("gear.info", { d: f(g1.d), da: f(g1.da), df: f(g1.df), p: f(g1.p) }));
    if (s.dims[1]) { const g2 = s.dims[1]; info.push(t("gear.info2", { z: g2.z, d: f(g2.d), a: f(s.centerDist), i: f(g2.z / g1.z, 3) })); }
    keyInfo();
    warn.push(...s.warnings.map(w => t(w, { x: f(Math.max(0, s.undercutX), 2) })));
    labels.push(...s.dims.map(g => `z${g.z} m${f(g.m)}`));
  } else {
    if (o.bore === "key" && o.keyAuto && !din) warn.push(t("gear.warnNoDin"));
    if (fx.rack) {
      info.push(t("gear.rackInfo", { l: f(fx.rack.length, 1), h: f(fx.rack.height, 1), p: f(Math.PI * o.module) }));
      labels.push(`rack m${f(o.module)}`);
      const pin = fx.rack.pinion;
      if (pin) {
        labels.push(`z${pin.z} m${f(o.module)}`);
        info.push(t("gear.pinionInfo", { z: pin.z, d: f(o.module * pin.z), h: f(pin.h) }));
        wheelNotes();
        if (pin.z < 17) warn.push(t("gear.warnUndercutPinion"));
      }
    } else if (fx.pulley) {
      const p = fx.pulley;
      labels.push(`${t("gear.belt." + o.belt)} z${p.z}`);
      info.push(t("gear.pulleyInfo", { od: f(p.od), d: f(p.d), p: f(BELTS[o.belt].pitch) }));
      if (o.flanges) { labels.push(t("gear.flange"), t("gear.flange")); info.push(t("gear.flangeInfo", { d: f(p.od + 4) })); }
      wheelNotes();
      info.push(t("gear.pulleyNote"));
    } else if (fx.sprocket) {
      const ch = CHAINS.find(c => c.id === o.chain) ?? CHAINS[0], sp = fx.sprocket;
      labels.push(`${ch.id} z${sp.z}`);
      info.push(t("gear.sprocketInfo", { d: f(sp.D), da: f(sp.da), df: f(sp.df), p: f(ch.p, 3), d1: f(ch.d1) }));
      wheelNotes();
    }
  }
  return { parts: fx.parts.map((p, i) => ({ ...p, label: labels[i] ?? "" })), info, warn, minGap: fx.minGap, din };
}

/** Texte für das Fenster in Rust (src-ui/gear.rs), schon übersetzt – alle gear.*-Texte (auch die Hinweise aus geargen.rs) */
function rustTexts(): Record<string, string> {
  const out: Record<string, string> = Object.fromEntries([...keysWithPrefix("gear."), "dlg.cancel"].map(k => [k, t(k)]));
  out._icon = icon("gear", 20);
  return out;
}

/** Teile einfügen, Werte merken, melden – für beide Fenster */
function insertGear(o: Opts, fx: GearFacts, log: (s: string) => void, done: () => void) {
  const b = withTexts(o, fx);
  if (!b.parts[0]?.area.length) return;
  saveSettings(KEY, o);
  placeParts(b.parts);
  log(t("gear.placed", { n: b.parts.length, what: t("gear.kind." + o.kind) }));
  done();
}

export function openGearDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/gear.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const mill = getMachineMode() === "mill";
    const tool = mill ? toolForShape(null) : null;
    const ctx = { mill, tool: tool ? tool.diameter : null };
    ui!.open_gear_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify(ctx), (json: string) => {
      const { o, r } = JSON.parse(json) as { o: Opts; r: GearFacts };
      insertGear(o, r, log, done);
    });
  }));
}

/** Teile nebeneinander (5 mm Abstand) in die Bettmitte, je Teil eine Gruppe */
function placeParts(parts: Part[]) {
  const st = app();
  const bed = bedSizeMm();
  const gap = 5;
  const bs = parts.map(p => bbox(p.area));
  const total = bs.reduce((s, b) => s + (b.x1 - b.x0), 0) + gap * (parts.length - 1);
  const cutL = getLayers().filter(l => l.mode === "line").sort((a, c) => c.power - a.power)[0];
  let x = bed.w / 2 - total / 2;
  const made: any[] = [];
  parts.forEach((p, i) => {
    const b = bs[i];
    const dx = x - b.x0, dy = bed.h / 2 - (b.y0 + b.y1) / 2;
    x += b.x1 - b.x0 + gap;
    const px: MultiPolygon = p.area.map(poly => poly.map(rg => rg.map(([gx, gy]) => [(gx + dx) * MM_TO_PIXEL, (gy + dy) * MM_TO_PIXEL] as [number, number])));
    const groupId = "gear-" + newId(), source = p.label.slice(0, 40);
    made.push(...toShapes(px, cutL ? { laserLayerId: cutL.id } : {}).map(s => ({ ...s, groupId, source })));
  });
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
}
