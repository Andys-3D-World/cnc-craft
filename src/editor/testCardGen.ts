/**
 * LASER-TESTKARTE – Fenster mit Vorschau. Rechnung: testCard.ts, Ablesen nach dem Lasern: testCardRead.ts.
 */
import { loadSettings, matchDefaults, saveSettings, editContext } from "./genRun";
import { app, bedSizeMm } from "./editorState";
import { createPolyline, MM_TO_PIXEL, newId, type Pt } from "../shapeTransform";
import type { LaserLayer } from "../laserLayers";
import { ensureLayer } from "./materialTest";
import { labelLoops } from "../materialGrid";
import { traceSingleLine } from "./singleLine";
import { isLaser } from "../machineMode";
import { machine } from "../machine";
import { keysWithPrefix, t } from "../i18n/i18n";
import { DEFAULT_CARD, LASER_TYPES, PANEL_IDS, type CardResult, type Role, type TestCardOptions } from "../testCard";
import { openTestCardRead, latestCardOnBed } from "./testCardRead";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_test_card";

export function cleanCard(raw: any): TestCardOptions {
  const o: TestCardOptions = { ...DEFAULT_CARD, ...matchDefaults(DEFAULT_CARD, raw) };
  o.panels = (Array.isArray(o.panels) ? o.panels : DEFAULT_CARD.panels).filter(p => (PANEL_IDS as readonly string[]).includes(p));
  if (!(LASER_TYPES as readonly string[]).includes(o.laserType)) o.laserType = "other";
  o.material = String(o.material).slice(0, 60);
  o.machine = String(o.machine).slice(0, 60);
  return o;
}

function load(): TestCardOptions {
  try { return cleanCard(JSON.parse(loadSettings(KEY) || "{}")); } catch { return { ...DEFAULT_CARD }; }
}

export function validCard(o: TestCardOptions): boolean {
  const ok = (v: number, min: number, max: number) => Number.isFinite(v) && v >= min && v <= max;
  const pw = (v: number) => ok(v, 0, 100), sp = (v: number) => ok(v, 1, 100000);
  return ok(o.cardW, 30, 2000) && ok(o.cardH, 30, 2000) && ok(o.thickness, 0, 50) && ok(o.laserW, 0, 100000)
    && pw(o.ePMin) && pw(o.ePMax) && ok(o.eCols, 1, 15) && sp(o.eSMin) && sp(o.eSMax) && ok(o.eRows, 1, 15) && ok(o.interval, 0.01, 10)
    && pw(o.cPMin) && pw(o.cPMax) && ok(o.cCols, 1, 15) && sp(o.cSMin) && sp(o.cSMax) && ok(o.cRows, 1, 15)
    && pw(o.refPower) && sp(o.refSpeed) && pw(o.cutPower) && sp(o.cutSpeed) && ok(o.iMin, 0.01, 10) && ok(o.iMax, 0.01, 10)
    && ok(o.scanMax, 0.01, 2) && ok(o.kerfMax, 0.05, 1) && pw(o.textPower) && sp(o.textSpeed) && ok(o.cell, 3, 40);
}

const LAYER_DATA = (o: TestCardOptions): Record<Role, Partial<LaserLayer>> => ({
  text: { mode: "line", power: o.textPower, speed: o.textSpeed, passes: 1 },
  engrave: { mode: "fill", power: o.refPower, speed: o.refSpeed, interval: o.interval, passes: 1, air: false },
  line: { mode: "line", power: o.refPower, speed: o.refSpeed, passes: 1, air: false },
  cut: { mode: "line", power: o.cutPower, speed: o.cutSpeed, passes: 1, air: o.cutAir }
});

async function insertCard(o: TestCardOptions, card: CardResult): Promise<number> {
  const ox = 10, oy = 10;
  const toW = (pts: { x: number; y: number }[]): Pt[] => pts.map(q => ({ x: (ox + q.x) * MM_TO_PIXEL, y: (oy + q.y) * MM_TO_PIXEL }));
  const data = LAYER_DATA(o);
  const layerId = (role: Role) => ensureLayer(t("tcard.layer." + role), data[role]).id;
  const ids: Partial<Record<Role, string>> = {};
  const id = (r: Role) => (ids[r] ??= layerId(r));
  const gid = "tcard-" + newId(), src = t("tcard.title");
  const made: any[] = [];
  for (const it of card.items) {
    if (it.kind === "poly") {
      made.push(createPolyline(toW(it.pts), it.closed, "on-line", { groupId: gid, source: src, laserLayerId: id(it.role), laserOverride: it.ov, ...(it.cell ? { cardCell: it.cell } : {}) }));
      continue;
    }
    const tr = await traceSingleLine({ text: it.text, font: "", heightMm: it.h, bold: false, italic: false, align: "left", lineSpacing: 170, letterSpacing: 0 });
    if (!tr.loops.length) continue;
    labelLoops({ text: it.text, x: it.x, y: it.y, align: it.align, rot: it.rot }, tr).forEach((pts, i) => {
      made.push(createPolyline(toW(pts), tr.closed?.[i] ?? false, "on-line", { groupId: gid, source: src, laserLayerId: id("text"), laserOverride: it.ov }));
    });
  }
  const st = app();
  st.shapes = [...st.shapes, ...made];
  st.selectedShapeIds = made.map(s => s.id);
  return made.length;
}

/** Texte für das Fenster in Rust (src-ui/tc.rs), schon übersetzt – alle tcard.*-Texte (auch die der Karte) und die geteilten */
function rustTexts(): Record<string, string> {
  const keys = [...keysWithPrefix("tcard."), "mt.cell", "mt.pMin", "mt.pMax", "mt.cols", "mt.rows", "mt.labelPower", "mt.labelSpeed", "laser.interval", "dlg.cancel"];
  return Object.fromEntries(keys.map(k => [k, t(k)]));
}

/** Karte einfügen, Werte merken, melden – für das Rust-Fenster */
async function placeCard(m: TestCardOptions, card: CardResult, log: (s: string) => void, done: () => void) {
  saveSettings(KEY, m);
  try {
    const n = await insertCard(m, card);
    log(t("tcard.done", { n, p: card.placed.length }));
    if (card.left.length) log("⚠ " + t("tcard.w.left", { list: card.left.map(p => t("tcard.p." + p)).join(", ") }));
  } catch {
    log(t("mt.fontError"));
  }
  done();
}

/** Z-Achse: verbundenes Board sagt keine Z-Strecke -> keine Fokus-Leiter */
const noZ = () => machine.connected && !(parseFloat(machine.settings.get("$132") ?? "1") > 0);

export function openTestCardDialog(log: (s: string) => void, done: () => void) {
  // das Fenster selbst läuft in Rust (src-ui/tc.rs)
  const inEdit = editContext(); // beim Bearbeiten: Werte des alten Laufs (das Fenster öffnet erst gleich)
  void loadRustUi().then(ui => inEdit(() => {
    const bed = bedSizeMm();
    const ctx = { notLaser: !isLaser(), hasOld: !!latestCardOnBed(), bedW: bed.w, bedH: bed.h };
    // noZ fragt das Rust-Fenster bei jeder Änderung (wie das alte Fenster); read öffnet das Ablese-Fenster der letzten Karte
    const host = { noZ, read: () => { const c = latestCardOnBed(); if (c) openTestCardRead(c.shapes, c.settings, log); } };
    ui!.open_test_card_dialog(JSON.stringify(rustTexts()), JSON.stringify(load()), JSON.stringify(ctx), host, (json: string) => {
      const { o, r } = JSON.parse(json) as { o: TestCardOptions; r: CardResult };
      if (!validCard(o)) return;
      void placeCard(o, r, log, done);
    });
  }));
}
