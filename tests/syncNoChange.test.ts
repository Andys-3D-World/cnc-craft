import "./rustGen.ts"; // loads the WebAssembly (stored lists are checked only in Rust)
// Workshop sync (libSync.ts) runs every minute and on every window focus and applies the shared libraries. When nothing
// is different, applying must not report a change: every report made the simulation and more rebuild (the window hung
// during a plasma job, 30.11.).
import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import ts from "typescript";
import { readFileSync, existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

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
    if (url.endsWith(".ts") && url.includes("/src/")) return { format: "module", shortCircuit: true,
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText };
    return next(url, ctx);
  }
});

const events: string[] = [];
const store = new Map<string, string>();
const G = globalThis as any;
G.localStorage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); }, removeItem: (k: string) => { store.delete(k); } };
G.CustomEvent ??= class extends Event { detail: unknown; constructor(n: string, o?: any) { super(n); this.detail = o?.detail; } };
G.window = G.window ?? { addEventListener() {}, removeEventListener() {} };
G.window.dispatchEvent = (e: Event) => { events.push(e.type); return true; };
G.document ??= { getElementById: () => null, addEventListener() {}, querySelector: () => null, querySelectorAll: () => [] };

for (const [name, mod, list, apply] of [
  ["plasma cuts", "../src/plasmaCuts.ts", "getCuts", "applySyncedCuts"],
  ["laser layers", "../src/laserLayers.ts", "getLayers", "applySyncedLayers"],
  ["tools", "../src/toolLibrary.ts", "getTools", "applySyncedTools"],
] as const) {
  test(`workshop sync: the same ${name} again report no change, a real change does`, async () => {
    const m: any = await import(mod);
    for (const init of ["initPlasmaCuts", "initLaserLayers", "initToolLibrary", "loadTools", "loadLayers"]) if (typeof m[init] === "function") try { m[init](); } catch { /* not needed */ }
    const now = m[list]();
    assert.ok(now.length > 0, "a library to start from");
    const same = JSON.parse(JSON.stringify(now));
    events.length = 0;
    assert.equal(m[apply](same, now.map((x: any) => x.id)), true);
    assert.deepEqual(events, [], "nothing different: no change reported");
    const other = JSON.parse(JSON.stringify(now));
    other[0].name = String(other[0].name) + " (2)";
    m[apply](other, now.map((x: any) => x.id));
    assert.ok(events.length > 0, "a real change is reported");
    assert.equal(m[list]()[0].name, other[0].name);
  });
}
