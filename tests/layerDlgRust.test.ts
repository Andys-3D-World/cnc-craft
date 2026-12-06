// Dialoge „Laser-Ebene“ und „Plasma-Schnitt“: ihr HTML kommt jetzt aus Rust (src-wasm/layerdlg.rs, Befehle layer_dlg und
// cut_dlg). Nur Markup – Lesen, Speichern und Löschen bleiben in laserLayers.ts / plasmaCuts.ts. Muss genau das geben,
// was layerDlgTs / cutDlgTs in src/ui/layerDlgHtml.ts geben: alle sieben Sprachen, Namen mit & < > " ', krumme Zahlen, -0.
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { cutDlgHtml, cutDlgTs, layerDlgHtml, layerDlgTs, type CutDlgIn, type LayerDlgIn } from "../src/ui/layerDlgHtml.ts";
// die Listen wie in laserLayers.ts (der Dialog bekommt sie beim Aufruf)
const LAYER_COLORS = ["#ff4040", "#3d8bff", "#2ecc71", "#ffb020", "#c06bff", "#00d0e0", "#ff6ec7", "#a0d911", "#ff8a3d", "#8a8fff", "#e0e0e0", "#b08960"];
const FILL_KINDS = ["lines", "cross", "rings"];

let seed = 5;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: readonly T[]): T => a[Math.floor(rnd() * a.length)];
const NUMS = [0, -0, 1, 50, 100, 1000, 0.1, 0.01, 12.5, 1e21, 1e-7, 123456.789, -3, 0.30000000000000004, 2.5e-5];
const NAMES = ["", "Ebene 1", `a"b<c>&d`, "it's", "😀 Holz", "<script>"];

test("laser layer and plasma cut dialogs from Rust equal the window's", () => {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  assert.equal(langs.length, 7);
  const trs: ((k: string) => string)[] = langs.map(d => (k: string) => d[k] ?? k);
  for (let i = 0; i < 5; i++) { const m = new Map<string, string>(); trs.push(k => { if (!m.has(k)) m.set(k, pick(["&", "<b>x</b>", "\"q\"", "it's", k, ""])); return m.get(k)!; }); }
  // alle Texte, die die beiden Dialoge brauchen (aus den TS-Fassungen abgelesen)
  const used = new Set<string>();
  const rec = (k: string) => { used.add(k); return k; };
  for (const isNew of [true, false]) {
    layerDlgTs(rec, { isNew, canDelete: true, colors: LAYER_COLORS, kinds: FILL_KINDS, l: { name: "", color: "", mode: "", power: 0, speed: 0, passes: 0,
      interval: 0, angle: 0, fillPower: 0, fillSpeed: 0, leadIn: 0, overcut: 0, zStep: 0 } });
    cutDlgTs(rec, { isNew, canDelete: true, colors: LAYER_COLORS, c: { name: "", color: "", speed: 0, kerf: 0, pierceHeight: 0, pierceDelay: 0,
      cutHeight: 0, leadIn: 0, leadOut: 0 } });
  }
  const TEXT_KEYS = [...used];
  let n = 0;
  for (let i = 0; i < 1500; i++) {
    const tr = trs[i % trs.length];
    const l: LayerDlgIn = {
      isNew: rnd() < 0.3, canDelete: rnd() < 0.5, colors: LAYER_COLORS, kinds: FILL_KINDS,
      l: {
        name: pick(NAMES), color: pick([...LAYER_COLORS, "#123456"]), mode: pick(["line", "fill", "fill+line", "odd"]),
        power: pick(NUMS), speed: pick(NUMS), passes: pick(NUMS), interval: pick(NUMS), angle: pick(NUMS),
        fillKind: pick([...FILL_KINDS, undefined, "x"]), fillPower: pick(NUMS), fillSpeed: pick(NUMS), leadIn: pick(NUMS),
        overcut: pick(NUMS), zStep: pick(NUMS), air: pick([true, false, undefined]),
      },
    };
    const wantL = layerDlgTs(tr, l);
    assert.equal(layerDlgHtml(tr, l), wantL);
    const txL: Record<string, string> = {};
    for (const k of TEXT_KEYS) txL[k] = tr(k);
    assert.equal(rustNow<{ html: string }>("layer_dlg", { ...l, tx: txL })?.html, wantL);
    const c: CutDlgIn = {
      isNew: rnd() < 0.3, canDelete: rnd() < 0.5, colors: pick([LAYER_COLORS, [], ["#000"]]),
      c: { name: pick(NAMES), color: pick([...LAYER_COLORS, "#000"]), speed: pick(NUMS), kerf: pick(NUMS), pierceHeight: pick(NUMS),
        pierceDelay: pick(NUMS), cutHeight: pick(NUMS), leadIn: pick(NUMS), leadOut: pick(NUMS) },
    };
    const wantC = cutDlgTs(tr, c);
    assert.equal(cutDlgHtml(tr, c), wantC);
    assert.equal(rustNow<{ html: string }>("cut_dlg", { ...c, tx: txL })?.html, wantC);
    n++;
  }
  assert.equal(n, 1500);
});

test("the dialogs really come from Rust, odd values use the window's own version", () => {
  const l: LayerDlgIn = { isNew: true, canDelete: false, colors: LAYER_COLORS, kinds: FILL_KINDS, l: { name: "x", color: LAYER_COLORS[0], mode: "line", power: 1, speed: 1, passes: 1, interval: 1,
    angle: 0, fillPower: 1, fillSpeed: 1, leadIn: 0, overcut: 0, zStep: 0 } };
  const r = rustNow<{ html: string }>("layer_dlg", { ...l, tx: {} });
  assert.equal(r?.html, layerDlgTs(k => k, l));
  // NaN geht nicht durch JSON – dann baut das Fenster selbst
  const odd = { ...l, l: { ...l.l, power: NaN } };
  assert.equal(layerDlgHtml(k => k, odd), layerDlgTs(k => k, odd));
  assert.ok(layerDlgTs(k => k, odd).includes('value="NaN"'));
});
