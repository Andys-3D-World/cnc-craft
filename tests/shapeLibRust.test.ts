// Formen-Bibliothek: Pfade und Vorschaubilder kommen jetzt aus Rust (src-wasm/shapelib.rs, Befehl shape_lib; das Fenster
// src-ui/slw.rs nutzt dieselbe Rechnung). Muss Zeichen für Zeichen SHAPES / shapeSvg aus src/editor/shapeLibrary.ts geben.
// Der Umriss (bisher vom Browser gemessen) wird in Rust genau gerechnet – hier gegen von Hand bekannte Werte geprüft;
// der Vergleich mit getBBox läuft in der Vorschau (32-Bit-Zahlen des Browsers).
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// shapeLibrary.ts läuft hier wie unter Vite (Pfade ohne Endung, JSON ohne Attribut) – wie in nodeGraphRust.test.ts
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.startsWith(".") && ctx.parentURL?.includes("/src/") && !/\.\w+$/.test(spec)) {
      const p = pathResolve(dirname(fileURLToPath(ctx.parentURL)), spec);
      if (existsSync(p + ".ts")) return { url: pathToFileURL(p + ".ts").href, shortCircuit: true };
    }
    return next(spec, ctx);
  },
  load(url, ctx, next) {
    if (url.endsWith(".json")) return { format: "module", source: "export default " + readFileSync(fileURLToPath(url), "utf8"), shortCircuit: true };
    if (url.endsWith(".ts") && url.includes("/src/")) return {
      format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText,
    };
    return next(url, ctx);
  },
});
const store = new Map<string, string>();
const G = globalThis as any;
G.localStorage ??= { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {}, cncState: { shapes: [] } };

const { SHAPES, CATS, shapeSvg } = await import("../src/editor/shapeLibrary.ts");

test("shape paths from Rust equal the library's", () => {
  const r = rustNow<{ shapes: { id: string; cat: string; d: string }[]; cats: string[] }>("shape_lib", {});
  assert.ok(r);
  assert.deepEqual(r.cats, CATS);
  assert.equal(r.shapes.length, SHAPES.length);
  for (let i = 0; i < SHAPES.length; i++) {
    assert.equal(r.shapes[i].id, SHAPES[i].id);
    assert.equal(r.shapes[i].cat, SHAPES[i].cat);
    assert.equal(r.shapes[i].d, SHAPES[i].d, SHAPES[i].id);
  }
});

test("shape outline and insert file", () => {
  const box = (d: string) => rustNow<{ box: number[] | null }>("shape_lib", { d })?.box;
  assert.deepEqual(box("M6 6 L94 6 L94 94 L6 94 Z"), [6, 6, 88, 88]);
  const circle = SHAPES.find(s => s.id === "circle")!.d;
  const c = box(circle)!;
  for (const [a, b] of c.map((v, i) => [v, [4, 4, 92, 92][i]])) assert.ok(Math.abs(a - b) < 1e-9);
  assert.equal(box(""), null);
  const f = rustNow<{ svg: string }>("shape_lib", { d: "M0 0 L10 0 L10 5 Z", size: 20, bedW: 300, bedH: 200 })?.svg;
  assert.equal(f, `<svg xmlns="http://www.w3.org/2000/svg" width="300mm" height="200mm" viewBox="0 0 300 200"><path transform="translate(140 95) scale(2)" d="M0 0 L10 0 L10 5 Z" fill="none" stroke="black"/></svg>`);
  assert.ok(shapeSvg(SHAPES[0]).startsWith('<svg viewBox="-2 -2 104 104" width="46"'));
});
