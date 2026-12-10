// Small sections of the right side and the toolbars: their HTML is only in Rust (src-wasm/panels.rs, command ui_panel).
// Checked here: every section builds in all seven languages, every text it asks for exists, texts are escaped, the Stop
// buttons are there, and the lists written out in the templates are the ones the window uses.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { FLY_TOOLS, PANEL_NAMES, panelHtml, type PanelName } from "../src/ui/panelTpl.ts";
import { PLASMA_OPS } from "../src/plasmaSpot.ts";
import { posts } from "../src/post/posts.ts";
import { WCS_LIST } from "../src/wcs.ts";
const POSTS = posts(); // Rust table (src-wasm/posts.rs)

const SLOTS: Record<string, Record<string, string>> = {
  spindlePanel: { ovMin: "10", ovMax: "200" },
  probePanel: { xyProbe: `<div id="xy">&"'</div>`, tcSettings: "" },
  leftBar: { "fly.shapes": "<b>s</b>", "fly.curves": "", "fly.measure": "&amp;" },
  editorBar: { matOpts: `<optgroup label="Holz"><option value="oak">Eiche</option></optgroup>` },
};
const NAMES: PanelName[] = [...PANEL_NAMES,
  ...Object.entries(FLY_TOOLS).flatMap(([g, items]) => items.map(i => `flyBtn.${g}.${i[0]}` as PanelName))];
const keysOf = (name: string) => rustNow<{ keys: string[] }>("ui_panel", { name, keys: true })?.keys;
const id = (k: string) => k;
const html = (name: PanelName, tr: (k: string) => string = id) => panelHtml(name, tr, SLOTS[name] ?? {});

const dir = new URL("../src/i18n/lang/", import.meta.url);
const LANGS = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);

test("every section builds in all languages and finds its texts", () => {
  assert.equal(NAMES.length, 48);
  assert.equal(LANGS.length, 7);
  for (const name of NAMES) {
    const keys = keysOf(name);
    assert.ok(keys && keys.length > 0, name);
    for (const d of LANGS) {
      for (const k of keys) assert.ok(k in d, `${name}: ${k}`);
      const h = html(name, k => d[k] ?? k);
      assert.ok(h.length > 20, name);
      assert.ok(!/\{(T|t|tip|ph|s|h|a|e):/.test(h), name);
    }
  }
});

test("texts are escaped, parts go in as they are", () => {
  for (const name of NAMES) {
    const h = html(name, () => `<img src=x onerror="1">&`);
    assert.ok(!h.includes("<img"), name);
    assert.ok(!/data-tip="[^"]*[<>]/.test(h), name); // a quote would end the attribute early and leave a raw bracket
  }
  assert.ok(html("probePanel").includes(SLOTS.probePanel.xyProbe));
  assert.ok(html("editorBar").includes(SLOTS.editorBar.matOpts));
});

test("the Stop buttons are there", () => {
  assert.ok(html("spindlePanel").includes('id="sp-off"'));
  assert.ok(html("plotterSettings").includes('id="plt-send-stop"'));
});

test("a missing part or an unknown section is an error", () => {
  assert.equal(rustNow("ui_panel", { name: "spindlePanel", tx: {} }), null);
  assert.equal(keysOf("nope"), undefined);
  assert.throws(() => panelHtml("spindlePanel", id));
  assert.throws(() => panelHtml("flyBtn.nope" as PanelName, id));
});

/** values of the options of the select with this id */
function options(h: string, sel: string): string[] {
  const m = new RegExp(`<select id="${sel}"[^>]*>([\\s\\S]*?)</select>`).exec(h);
  assert.ok(m, sel);
  return [...m[1].matchAll(/<option value="([^"]*)"/g)].map(x => x[1]);
}

test("the lists in the templates are the window's", () => {
  // the workshop presets come from workshopPanel.ts, which needs the window – read its source
  const src = readFileSync(new URL("../src/ui/workshopPanel.ts", import.meta.url), "utf8");
  const body = /const PRESETS[^=]*= \{([\s\S]*?)\n\};/.exec(src)![1];
  assert.deepEqual(options(html("workshopPanel"), "ws-preset"), [...body.matchAll(/^  (\w+): \{/gm)].map(x => x[1]));
  assert.deepEqual(options(html("plotterPen"), "plt-pen"), Array.from({ length: 8 }, (_, i) => String(i + 1)));
  assert.deepEqual(options(html("plotterSettings"), "plt-baud"), ["9600", "19200", "38400", "57600", "115200"]);
  assert.deepEqual(options(html("postRows"), "post-id"), POSTS.map(p => p.id));
  const plasma = NAMES.map(n => html(n)).find(h => h.includes('id="plasma-spottime"'))!;
  const spotMs = (spotTime: number) => rustNow<{ spotTime: number }>("layer_cuts_check", { job: { op: "plasmaSet", s: { spotTime } } })!.spotTime;
  assert.ok(plasma.includes(`id="plasma-spottime" min="${spotMs(-1)}" max="${spotMs(1e9)}"`));
  assert.deepEqual(options(html("plasmaCuts"), "plasma-op").filter(Boolean), PLASMA_OPS);
  const wcs = html("wcsRow");
  for (const w of WCS_LIST) assert.ok(wcs.includes(`<option value="${w}">${w}</option>`), w);
  const xy = html("xyProbe");
  assert.deepEqual([...xy.matchAll(/data-kind="(\w+)"/g)].map(x => x[1]), ["outer", "inner", "edge", "hole", "part"]);
  assert.match(xy, /id="xyp-search"[^>]* min="2"/); // limits: clean_xy in xyprobe.rs
  assert.match(xy, /id="xyp-along"[^>]* min="3"/);
  // every tool of a group is in the left bar
  const left = html("leftBar");
  for (const items of Object.values(FLY_TOOLS)) for (const [tool] of items) assert.ok(left.includes(`fly-item" data-tool="${tool}"`), tool);
});
