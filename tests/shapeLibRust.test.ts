// Formen-Bibliothek: Pfade und Vorschaubilder kommen aus Rust (src-wasm/shapelib.rs, Befehl shape_lib; das Fenster
// src-ui/slw.rs nutzt dieselbe Rechnung). Die Pfade selbst sind in tablesRust.test.ts Zeichen für Zeichen gegen die alte
// TypeScript-Liste geprüft. Der Umriss (bisher vom Browser gemessen) wird in Rust genau gerechnet – hier gegen von Hand
// bekannte Werte geprüft; der Vergleich mit getBBox läuft in der Vorschau (32-Bit-Zahlen des Browsers).
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { pinned } from "./pinned.ts";

const SHAPES = pinned<Record<string, { id: string; cat: string; d: string }[]>>("tables").shapes;

test("shape outline and insert file", () => {
  const box = (d: string) => rustNow<{ box: number[] | null }>("shape_lib", { d })?.box;
  assert.deepEqual(box("M6 6 L94 6 L94 94 L6 94 Z"), [6, 6, 88, 88]);
  const circle = SHAPES.find(s => s.id === "circle")!.d;
  const c = box(circle)!;
  for (const [a, b] of c.map((v, i) => [v, [4, 4, 92, 92][i]])) assert.ok(Math.abs(a - b) < 1e-9);
  assert.equal(box(""), null);
  const f = rustNow<{ svg: string }>("shape_lib", { d: "M0 0 L10 0 L10 5 Z", size: 20, bedW: 300, bedH: 200 })?.svg;
  assert.equal(f, `<svg xmlns="http://www.w3.org/2000/svg" width="300mm" height="200mm" viewBox="0 0 300 200"><path transform="translate(140 95) scale(2)" d="M0 0 L10 0 L10 5 Z" fill="none" stroke="black"/></svg>`);
});
