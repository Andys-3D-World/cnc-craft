// Single-line font: TypeScript (src/editor/singleLine.ts) and Rust (src-tauri/src/singleline.rs) must turn text into the
// same open lines. This test pins the TypeScript answers in tests/fixtures/singleline-cases.json.gz;
// `cargo test same_single_line_text` runs the same texts in Rust.
// In the app the font file is read by the browser (DOMParser). Node has none, so tests/svgFontShim.ts reads the few elements
// of the font here; that it reads the font like the browser was checked once in the preview (same lines for all cases).
// After a wanted change: UPDATE_FIXTURES=1 node --test tests/singleLineRust.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import { registerHooks } from "node:module";
import ts from "typescript";
import { existsSync } from "node:fs";
import { dirname, resolve as pathResolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

// Pfade ohne Endung wie unter Vite (wie in nodeGraph.test.ts)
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
      source: ts.transpileModule(readFileSync(fileURLToPath(url), "utf8"), { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } }).outputText
    };
    return next(url, ctx);
  }
});

const G = globalThis as any;
const store = new Map<string, string>();
G.localStorage ??= { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => store.set(k, v), removeItem: (k: string) => store.delete(k) };
G.window ??= { dispatchEvent() {}, addEventListener() {} };
await import("./svgFontShim.ts");
// the single-line font is only laid out by Rust (WebAssembly) – npm test builds the file first
const rnSL = await import("../src/wasm/rustNow.ts");
assert.ok(await rnSL.loadRustNow(readFileSync(new URL("../public/wasm/cnc_core.wasm", import.meta.url))), "public/wasm/cnc_core.wasm");

const { traceSingleLine } = await import("../src/editor/singleLine.ts");
const { singleLineParams, singleLineSummary } = await import("../src/editor/singleLineRust.ts");
const file = new URL("./fixtures/singleline-cases.json.gz", import.meta.url);

test("single-line font: pinned result for Rust (singleline-cases.json.gz)", async () => {
  const cases: { name: string; p: unknown; want: unknown }[] = [];
  const add = async (name: string, over: Record<string, unknown>) => {
    const p = { text: "CNC Craft", font: "Relief SingleLine", heightMm: 20, bold: false, italic: false, align: "left", lineSpacing: 170, letterSpacing: 0, ...over } as any;
    cases.push({ name, p: singleLineParams(p), want: singleLineSummary(await traceSingleLine(p)) });
  };
  await add("default", {});
  await add("kerning pairs", { text: "AT AV AW To Ty LT" });
  await add("two lines, centred", { text: "Hello\nWorld!", align: "center" });
  await add("three lines, right, wide spacing", { text: "A\nBCD\nEF", align: "right", lineSpacing: 250 });
  await add("windows line ends", { text: "ab\r\ncd\r\n" });
  await add("italic", { text: "Italic 123", italic: true });
  await add("letter spacing", { text: "Spaced", letterSpacing: 2 });
  await add("negative letter spacing", { text: "Tight", letterSpacing: -1.5 });
  await add("spaces with letter spacing", { text: "a b  c", letterSpacing: 2 });
  await add("tab with letter spacing", { text: "a\tb", letterSpacing: 1.5 });
  await add("centred with letter spacing", { text: "Top\nlong line", align: "center", letterSpacing: 1.2 });
  await add("small", { text: "small text", heightMm: 2.5 });
  await add("large", { text: "XL", heightMm: 300 });
  await add("accents and signs", { text: "Äöüß ÆØÅ ñ ç € & % ? ! @ # ( ) [ ] { } / \\ \" ' < >" });
  await add("digits and punctuation", { text: "0123456789 .,:;-+=_*" });
  await add("unknown characters", { text: "a😀b中c" });
  await add("tab and other spaces", { text: "a\tb c d" });
  await add("only spaces", { text: "   " });
  await add("empty", { text: "" });
  await add("empty lines", { text: "\n\nX\n" });
  await add("long text", { text: "The quick brown fox jumps over the lazy dog. ".repeat(12) });
  await add("all printable ASCII", { text: Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)).join("") });
  await add("line spacing small", { text: "1\n2\n3", lineSpacing: 20 });
  const out = JSON.stringify(cases) + "\n";
  // the text comes from Rust now (own field order): the content is compared (numbers to 1e-9)
  if (process.env.UPDATE_FIXTURES) { writeFileSync(file, gzipSync(out, { level: 9 })); return; }
  const { near } = await import("./rustGen.ts");
  near(JSON.parse(out), JSON.parse(gunzipSync(readFileSync(file)).toString()), "fixture");
});
