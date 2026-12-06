/**
 * KOSTENRECHNER (Reiter Fräsen/Laser → „Kosten berechnen“)
 *
 * Was kostet das Teil, was sollte es kosten?
 *  - Maschinenzeit: Laufzeit aus dem G-Code (dieselbe Schätzung wie in der Simulation) × Maschinen-Stundensatz
 *  - Material: Fläche (Umriss aller Teile + Rand, oder die ganze Platte) × Preis pro m², plus Verschnitt %
 *  - Arbeit: Einrichten einmal pro Auftrag + Nacharbeit pro Stück, × eigener Stundensatz
 *  - Extras pro Stück (Kleinteile, Verpackung)
 *  - Stückzahl und Aufschlag % → Selbstkosten und Verkaufspreis pro Stück und gesamt
 *  - Preisliste für Material (Name → Preis/m²); beim Laser wird der Eintrag zum Material der benutzten Ebenen
 *    (z. B. „Pappel-Sperrholz 4 mm“) von selbst gewählt
 *  - Mengenrabatt: bis zu 3 Staffeln „ab n Stück → Aufschlag %“
 *  - Export der Aufstellung als CSV (Excel, Rechnungsprogramm)
 * Die Sätze werden gemerkt (localStorage), die Stückzahl auch.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { layersUsedBy } from "../laserLayers";
import { isLaser } from "../machineMode";
import { t, currentLanguage, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { generateGcodeFull } from "../cam";
import { parseGcodeProgram } from "../sim/gcodeParser";
import { motionLimits } from "../sim/motionLimits";
import { groupBounds, MM_TO_PIXEL } from "../shapeTransform";
import { getStock } from "../stock";
import { calcCost, type CostOptions, type CostResult } from "../costCore";
import { dialogCalc } from "../dialogCalc";
export { calcCost, type CostOptions, type CostResult } from "../costCore";

const KEY = "cnc_craft_cost";
const DEF: CostOptions = {
  machineRate: 3, matPrice: 15, matArea: "parts", waste: 15, setupMin: 10, pieceMin: 5,
  laborRate: 20, extra: 0, qty: 1, markup: 30, currency: "€",
  prices: [], matName: "", tiersOn: false,
  tiers: [{ qty: 10, markup: 25 }, { qty: 50, markup: 20 }, { qty: 100, markup: 15 }]
};
const NUMS = ["machineRate", "matPrice", "waste", "setupMin", "pieceMin", "laborRate", "extra", "qty", "markup"] as const;

function load(): CostOptions {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    const o: any = { ...DEF };
    for (const k of NUMS) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (s.matArea === "sheet") o.matArea = "sheet";
    if (typeof s.currency === "string" && s.currency.trim()) o.currency = s.currency.trim().slice(0, 4);
    o.qty = Math.max(1, Math.round(o.qty));
    o.prices = Array.isArray(s.prices) ? s.prices
      .filter((x: any) => x && typeof x.name === "string" && x.name.trim() && Number(x.price) >= 0)
      .slice(0, 100).map((x: any) => ({ name: x.name.trim().slice(0, 60), price: Number(x.price) })) : [];
    o.matName = typeof s.matName === "string" && o.prices.some((x: any) => x.name === s.matName) ? s.matName : "";
    o.tiersOn = s.tiersOn === true;
    o.tiers = DEF.tiers.map((d, i) => {
      const x = Array.isArray(s.tiers) ? s.tiers[i] : null;
      return { qty: Number(x?.qty) >= 0 ? Math.round(Number(x.qty)) : d.qty, markup: Number(x?.markup) >= 0 ? Number(x.markup) : d.markup };
    });
    return o;
  } catch { return { ...DEF, prices: [], tiers: DEF.tiers.map(x => ({ ...x })) }; }
}

function hms(s: number): string {
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = Math.round(s % 60);
  return h > 0 ? `${h} h ${String(m).padStart(2, "0")} min` : m > 0 ? `${m} min ${String(sec).padStart(2, "0")} s` : `${sec} s`;
}

type Price = { name: string; price: number };
/** Ergebnis-Liste: Zeile, Trennstrich oder grüner Block (Verkaufspreis) */
type Item = { t: "row"; k: string; v: string; s?: boolean } | { t: "hr" } | { t: "green"; rows: Item[] };

/** Felder lesen (val(id) = Text im Feld); ungültig/negativ → Standardwert */
function readCost(val: (id: string) => string, tiersOn: boolean, prices: Price[]): CostOptions {
  const n = (id: string, d: number) => { const v = parseFloat(val(id)); return Number.isFinite(v) && v >= 0 ? v : d; };
  return {
    machineRate: n("co-mrate", DEF.machineRate), matPrice: n("co-mprice", DEF.matPrice),
    matArea: val("co-area") === "sheet" ? "sheet" : "parts", waste: n("co-waste", DEF.waste),
    setupMin: n("co-setup", DEF.setupMin), pieceMin: n("co-piece", DEF.pieceMin), laborRate: n("co-lrate", DEF.laborRate),
    extra: n("co-extra", DEF.extra), qty: Math.max(1, Math.round(n("co-qty", 1))), markup: n("co-markup", DEF.markup),
    currency: val("co-cur").trim().slice(0, 4) || DEF.currency,
    prices, matName: val("co-mat"),
    tiersOn,
    tiers: [0, 1, 2].map(i => ({ qty: Math.round(n("co-tq" + i, 0)), markup: n("co-tm" + i, 0) }))
  };
}

/** Eintrag der Preisliste speichern (gleicher Name ohne Groß/klein = ändern); gibt den gewählten Namen, null = Name fehlt */
function addPrice(prices: Price[], rawName: string, rawPrice: string): string | null {
  const name = rawName.trim().slice(0, 60), v = parseFloat(rawPrice);
  if (!name) return null;
  const price = Number.isFinite(v) && v >= 0 ? v : 0;
  const x = prices.find(p => p.name.toLowerCase() === name.toLowerCase());
  if (x) x.price = price; else prices.push({ name, price });
  prices.sort((a, b) => a.name.localeCompare(b.name));
  return x ? x.name : name;
}

/** Ergebnis für Anzeige, Kopieren und CSV */
function costResult(r: CostResult, o: CostOptions) {
  const fmt = (v: number) => v.toLocaleString(currentLanguage(), { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const c = (v: number) => `${fmt(v)} ${o.currency}`;
  const row = (k: string, v: string, s = false): Item => ({ t: "row", k, v, s });
  const hr: Item = { t: "hr" };
  const items: Item[] = [
    row(t("cost.time"), hms(r.timeS) + (o.qty > 1 ? ` × ${o.qty}` : "")),
    row(t("cost.area"), `${r.areaM2.toLocaleString(currentLanguage(), { maximumSignificantDigits: 3 })} m²` + (o.qty > 1 ? ` × ${o.qty}` : "")),
    hr,
    row(t("cost.gMachine"), c(r.machine)),
    row(t("cost.gMaterial"), c(r.material)),
    row(t("cost.gLabor"), c(r.labor)),
    ...(r.extras > 0 ? [row(t("cost.extras"), c(r.extras))] : []),
    hr,
    row(t("cost.total"), c(r.total), true),
    ...(o.qty > 1 ? [row(t("cost.perPiece"), c(r.perPiece))] : []),
    hr,
    row(t(r.tier ? "cost.markupTier" : "cost.markup"), `${fmt(r.markup)} %`),
    { t: "green", rows: [row(t("cost.pricePiece"), c(r.pricePiece), true),
      ...(o.qty > 1 ? [row(t("cost.priceTotal", { n: o.qty }), c(r.priceTotal), true)] : [])] },
    row(t("cost.profit"), c(r.priceTotal - r.total)),
  ];
  const csvRows: [string, number | string, string][] = [
    [t("cost.qty"), o.qty, t("cost.pcs")],
    [t("cost.time"), +(r.timeS / 60).toFixed(2), "min"],
    [t("cost.area"), +r.areaM2.toFixed(5), "m²"],
    ...(o.matName ? [[t("cost.matList"), o.matName, ""] as [string, string, string]] : []),
    [t("cost.gMachine"), +r.machine.toFixed(2), o.currency], [t("cost.gMaterial"), +r.material.toFixed(2), o.currency],
    [t("cost.gLabor"), +r.labor.toFixed(2), o.currency], [t("cost.extras"), +r.extras.toFixed(2), o.currency],
    [t("cost.total"), +r.total.toFixed(2), o.currency], [t("cost.perPiece"), +r.perPiece.toFixed(2), o.currency],
    [t("cost.markup"), +r.markup.toFixed(2), "%"],
    [t("cost.pricePiece"), +r.pricePiece.toFixed(2), o.currency], [t("cost.priceTotal", { n: o.qty }), +r.priceTotal.toFixed(2), o.currency],
    [t("cost.profit"), +(r.priceTotal - r.total).toFixed(2), o.currency]
  ];
  const text = [
    `${t("cost.title")} – ${o.qty} ${t("cost.pcs")}`,
    `${t("cost.time")}: ${hms(r.timeS)}`,
    `${t("cost.gMachine")}: ${c(r.machine)}`, `${t("cost.gMaterial")}: ${c(r.material)}`, `${t("cost.gLabor")}: ${c(r.labor)}`,
    ...(r.extras > 0 ? [`${t("cost.extras")}: ${c(r.extras)}`] : []),
    `${t("cost.total")}: ${c(r.total)}`,
    `${t("cost.pricePiece")}: ${c(r.pricePiece)}`,
    ...(o.qty > 1 ? [`${t("cost.priceTotal", { n: o.qty })}: ${c(r.priceTotal)}`] : [])
  ].join("\n");
  return { items, csvRows, text };
}

/** Kopieren und CSV-Export */
async function copyText(text: string, log: (s: string) => void) {
  try { await navigator.clipboard.writeText(text); log(t("cost.copied")); } catch { log(text); }
}
// CSV: Dezimalkomma-Sprachen bekommen „;“ als Trenner (so öffnet Excel die Datei richtig)
async function saveCsv(csvRows: [string, number | string, string][], log: (s: string) => void) {
  const comma = (1.5).toLocaleString(currentLanguage()).includes(",");
  const sep = comma ? ";" : ",";
  const cell = (v: number | string) => {
    const s = typeof v === "number" ? (comma ? String(v).replace(".", ",") : String(v)) : v;
    return /[";,\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const csv = "\ufeff" + [[t("cost.csvItem"), t("cost.csvValue"), t("cost.csvUnit")], ...csvRows].map(r => r.map(cell).join(sep)).join("\r\n") + "\r\n";
  try {
    const path = await save({ title: t("cost.csv"), defaultPath: t("cost.csvFile"), filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (!path) return;
    await writeFile(path, new TextEncoder().encode(csv));
    log(t("cost.csvSaved", { p: path }));
  } catch (err) { log(t("gcw.saveError", { e: String(err) })); }
}

type CostIn = { timeS: number; areaM2: number; o: CostOptions };

export async function openCostDialog(shapes: any[], log: (s: string) => void) {
  const res = await generateGcodeFull(shapes, { flat: true, preview: true }), gcode = res.gcode;
  if (!gcode) { log(res.none); return; }
  const timeS = parseGcodeProgram(gcode.split("\n"), { motion: motionLimits() }).totalTime;
  // Fläche der Teile: Umriss aller Formen + 5 mm Rand ringsum
  const b = groupBounds(shapes.filter((s: any) => s.type !== "image" && !s.keepOut));
  const partsM2 = b ? ((b.maxX - b.minX) / MM_TO_PIXEL + 10) * ((b.maxY - b.minY) / MM_TO_PIXEL + 10) / 1e6 : 0;
  // Laser: Material der benutzten Ebenen, z. B. „Pappel-Sperrholz 4 mm“ – passender Eintrag der Preisliste wird gewählt
  const guess = isLaser() ? layersUsedBy(shapes).map(l => [l.material, l.thickness > 0 ? `${+l.thickness.toFixed(2)} mm` : ""].filter(Boolean).join(" ")).find(x => x.trim()) || "" : "";
  await openCostWindow(timeS, partsM2, getStock(), guess, log);
}

/** das Fenster selbst (Laufzeit und Fläche schon bekannt) – getrennt, damit man es auch ohne G-Code prüfen kann */
export async function openCostWindow(timeS: number, partsM2: number, st: { w: number; h: number }, guess: string, log: (s: string) => void) {
  const sheetM2 = st.w * st.h / 1e6;
  const init = load();
  if (guess) {
    const g = guess.toLowerCase();
    const hit = init.prices.find(x => x.name.toLowerCase() === g) || init.prices.find(x => x.name.toLowerCase().includes(g) || g.includes(x.name.toLowerCase()));
    if (hit) init.matName = hit.name;
  }
  const sel = init.prices.find(x => x.name === init.matName);
  if (sel) init.matPrice = sel.price;
  // das Fenster zeichnet Rust (src-ui), Rechnen, Kopieren und CSV bleiben hier
  openCostRust(await loadRustUi(), { timeS, partsM2, sheetM2, st, init, guess }, log);
}

type Prep = { timeS: number; partsM2: number; sheetM2: number; st: { w: number; h: number }; init: CostOptions; guess: string };

function openCostRust(ui: any, { timeS, partsM2, sheetM2, st, init, guess }: Prep, log: (s: string) => void) {
  document.getElementById("cost-overlay")?.remove();
  const texts = Object.fromEntries([...keysWithPrefix("cost."), "dlg.close"].map(k => [k, t(k)]));
  const prices = init.prices.map(x => ({ ...x }));
  let text = "";
  let csvRows: [string, number | string, string][] = [];
  let onResult: ((items: string) => void) | null = null;
  const calc = dialogCalc<CostIn, ReturnType<typeof calcCost>>("calc_check", x => ({ job: { op: "cost", ...x } }), x => calcCost(x.timeS, x.areaM2, x.o), (r, o) => {
    if (!document.getElementById("cost-overlay")) return;
    const out = costResult(r, o.o);
    text = out.text; csvRows = out.csvRows;
    onResult?.(JSON.stringify(out.items));
  });
  const host = {
    bind: (cb: (items: string) => void) => { onResult = cb; },
    // vals: Feld-Kennung → Text; gibt die Währung zurück (für die Einheiten)
    update: (vals: string) => {
      const v = JSON.parse(vals) as Record<string, string | boolean>;
      const o = readCost(id => String(v[id] ?? ""), v["co-tiers"] === true, prices);
      try { localStorage.setItem(KEY, JSON.stringify(o)); } catch { /* egal */ }
      calc.request({ timeS, areaM2: o.matArea === "sheet" ? sheetM2 : partsM2, o: JSON.parse(JSON.stringify(o)) });
      return o.currency;
    },
    prices: () => JSON.stringify(prices.map(x => x.name)),
    priceOf: (name: string) => { const x = prices.find(p => p.name === name); return x ? String(x.price) : null; },
    // Preis eines gewählten Eintrags ändern = Eintrag ändern
    setPrice: (name: string, val: string) => { const x = prices.find(p => p.name === name), v = parseFloat(val); if (x && Number.isFinite(v) && v >= 0) x.price = v; },
    addPrice: (name: string, val: string) => addPrice(prices, name, val),
    delPrice: (name: string) => { const i = prices.findIndex(p => p.name === name); if (i >= 0) prices.splice(i, 1); },
    copy: async () => { await calc.settle(); await copyText(text, log); },
    csv: async () => { await calc.settle(); await saveCsv(csvRows, log); },
    close: () => calc.close(),
  };
  const s = (v: number) => String(v);
  ui.open_cost_dialog(JSON.stringify(texts), JSON.stringify({
    machineRate: s(init.machineRate), matPrice: s(init.matPrice), matArea: init.matArea, waste: s(init.waste), setupMin: s(init.setupMin),
    pieceMin: s(init.pieceMin), laborRate: s(init.laborRate), extra: s(init.extra), qty: s(init.qty), markup: s(init.markup),
    currency: init.currency, matName: prices.some(x => x.name === init.matName) ? init.matName : "", tiersOn: init.tiersOn,
    tiers: init.tiers.map(x => [s(x.qty), s(x.markup)]), guess, sheetW: Math.round(st.w), sheetH: Math.round(st.h),
    prices: prices.map(x => x.name),
  }), host);
}
