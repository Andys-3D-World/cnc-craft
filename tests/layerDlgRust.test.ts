// Dialoge „Laser-Ebene“ und „Plasma-Schnitt“: ihr HTML kommt nur aus Rust (src-wasm/layerdlg.rs, Befehle layer_dlg und
// cut_dlg; dieselbe Datei nutzt das Rust-Fenster src-ui/layerw.rs, das auch Zahlen, die JSON nicht trägt, zu 0 macht). Es muss genau das geben,
// was die frühere TypeScript-Fassung gab (festgehalten in fixtures/layerdlg-pinned.json.gz, samt der Texte, die sie bekam):
// alle sieben Sprachen, Namen mit & < > " ', krumme Zahlen, -0.
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { pinned } from "./pinned.ts";

/** je Fall: welche Textsammlung (Nummer), Eingaben, und was die frühere Fassung baute */
interface Pin { tx: Record<string, string>[]; cases: { k: number; l: Record<string, unknown>; c: Record<string, unknown>; wantL: string; wantC: string }[] }

test("laser layer and plasma cut dialogs from Rust equal the former window's", () => {
  const p = pinned<Pin>("layerdlg");
  assert.equal(p.tx.length, 12);
  assert.equal(p.cases.length, 300);
  for (const { k, l, c, wantL, wantC } of p.cases) {
    const tx = p.tx[k];
    assert.equal(rustNow<{ html: string }>("layer_dlg", { ...l, tx })?.html, wantL);
    assert.equal(rustNow<{ html: string }>("cut_dlg", { ...c, tx })?.html, wantC);
  }
});
