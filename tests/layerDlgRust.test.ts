// Dialoge „Laser-Ebene“ und „Plasma-Schnitt“: ihr HTML kommt nur noch aus Rust (src-wasm/layerdlg.rs, Befehle layer_dlg und
// cut_dlg). Nur Markup – Lesen, Speichern und Löschen bleiben in laserLayers.ts / plasmaCuts.ts. Es muss genau das geben,
// was die frühere TypeScript-Fassung gab (festgehalten in fixtures/layerdlg-pinned.json.gz, samt der Texte, die sie bekam):
// alle sieben Sprachen, Namen mit & < > " ', krumme Zahlen, -0.
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { cutDlgHtml, layerDlgHtml, type CutDlgIn, type LayerDlgIn } from "../src/ui/layerDlgHtml.ts";
import { pinned } from "./pinned.ts";
// die Listen wie in laserLayers.ts (der Dialog bekommt sie beim Aufruf)
const FILL_KINDS = ["lines", "cross", "rings"];
const LAYER_COLORS = ["#ff4040", "#3d8bff", "#2ecc71", "#ffb020", "#c06bff", "#00d0e0", "#ff6ec7", "#a0d911", "#ff8a3d", "#8a8fff", "#e0e0e0", "#b08960"];

/** je Fall: welche Textsammlung (Nummer), Eingaben, und was die frühere Fassung baute */
interface Pin { tx: Record<string, string>[]; cases: { k: number; l: LayerDlgIn; c: CutDlgIn; wantL: string; wantC: string }[] }

test("laser layer and plasma cut dialogs from Rust equal the former window's", () => {
  const p = pinned<Pin>("layerdlg");
  assert.equal(p.tx.length, 12);
  assert.equal(p.cases.length, 300);
  for (const { k, l, c, wantL, wantC } of p.cases) {
    const tx = p.tx[k];
    const tr = (key: string) => tx[key] ?? key;
    assert.equal(rustNow<{ html: string }>("layer_dlg", { ...l, tx })?.html, wantL);
    assert.equal(layerDlgHtml(tr, l), wantL);
    assert.equal(rustNow<{ html: string }>("cut_dlg", { ...c, tx })?.html, wantC);
    assert.equal(cutDlgHtml(tr, c), wantC);
  }
});

test("odd values: numbers JSON can't carry show as 0, the dialog still comes from Rust", () => {
  const l: LayerDlgIn = { isNew: true, canDelete: false, colors: LAYER_COLORS, kinds: FILL_KINDS, l: { name: "x", color: LAYER_COLORS[0], mode: "line", power: 1, speed: 1, passes: 1, interval: 1,
    angle: 0, fillPower: 1, fillSpeed: 1, leadIn: 0, overcut: 0, zStep: 0 } };
  const odd = { ...l, l: { ...l.l, power: NaN, speed: Infinity } };
  const h = layerDlgHtml(k => k, odd);
  assert.equal(h, layerDlgHtml(k => k, { ...l, l: { ...l.l, power: 0, speed: 0 } }));
  assert.ok(h.includes('id="ll-ok"') && !h.includes("NaN"));
  const c: CutDlgIn = { isNew: false, canDelete: true, colors: LAYER_COLORS, c: { name: "c", color: "#000", speed: NaN, kerf: 1, pierceHeight: 1, pierceDelay: 1, cutHeight: 1, leadIn: 1, leadOut: 1 } };
  const hc = cutDlgHtml(k => k, c);
  assert.ok(hc.includes('id="pc-ok"') && !hc.includes("NaN"));
});
