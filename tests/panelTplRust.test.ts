// Kleine Abschnitte der rechten Seite (Spindel, Antasten, Laser, Plasma, Drehbank, Plotter, Rohteil, Orte …) und die
// Werkzeugleisten links und oben (toolbarTpl.ts): ihr HTML
// kommt jetzt aus Rust (src-wasm/panels.rs, Befehl ui_panel, erzeugt von scripts/genPanelTpl.mjs). Nur Markup – die
// Knöpfe binden weiterhin die einzelnen Module. Muss genau das geben, was PANELS_TS in src/ui/panelTpl.ts gibt:
// alle sieben Sprachen, Texte mit & < > " ' und leere Texte.
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { rustNow } from "../src/wasm/rustNow.ts";
import { PANELS_TS, panelHtml, type PanelName } from "../src/ui/panelTpl.ts";

let seed = 11;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: T[]): T => a[Math.floor(rnd() * a.length)];

const SLOTS: Record<string, Record<string, string>> = {
  spindlePanel: { ovMin: "10", ovMax: "200" },
  probePanel: { xyProbe: `<div id="xy">&"'</div>`, tcSettings: "" },
  leftBar: { "fly.shapes": "<b>s</b>", "fly.curves": "", "fly.measure": "&amp;" },
  editorBar: { matOpts: `<optgroup label="Holz"><option value="oak">Eiche</option></optgroup>` },
};

test("right-panel sections from Rust equal the window's", () => {
  const dir = new URL("../src/i18n/lang/", import.meta.url);
  const langs = readdirSync(dir).filter(f => f.endsWith(".json")).map(f => JSON.parse(readFileSync(new URL(f, dir), "utf8")) as Record<string, string>);
  assert.equal(langs.length, 7);
  const trs: ((k: string) => string)[] = langs.map(d => (k: string) => d[k] ?? k);
  trs.push(k => k);
  for (let i = 0; i < 15; i++) {
    const m = new Map<string, string>();
    trs.push(k => { if (!m.has(k)) m.set(k, pick(["&", "<b>", "\"x\"", "it's", "😀", k, "", "{T:x}", "a>b"]) + pick(["", "a", "<", "'"])); return m.get(k)!; });
  }
  const names = Object.keys(PANELS_TS) as PanelName[];
  // 26 Abschnitte rechts, 3 Leisten/Knöpfe, 19 Gruppen-Knöpfe (je Werkzeug einer Werkzeug-Gruppe)
  assert.equal(names.length, 48);
  let n = 0;
  for (const name of names) {
    const keys = rustNow<{ keys: string[] }>("ui_panel", { name, keys: true })?.keys;
    assert.ok(keys && keys.length > 0, name);
    // Rust fragt genau die Texte ab, die die TS-Fassung braucht
    const used = new Set<string>();
    PANELS_TS[name](k => { used.add(k); return k; }, SLOTS[name] ?? {});
    assert.deepEqual([...new Set(keys)].sort(), [...used].sort(), name);
    for (const tr of trs) {
      const s = SLOTS[name] ?? {};
      const want = PANELS_TS[name](tr, s);
      const tx: Record<string, string> = {};
      for (const k of keys) tx[k] = tr(k);
      assert.equal(rustNow<{ html: string }>("ui_panel", { name, tx, s })?.html, want, name);
      assert.equal(panelHtml(name, tr, s), want, name);
      n++;
    }
  }
  assert.equal(n, 48 * trs.length);
});

test("missing parts fall back to the window's own version", () => {
  // ohne Regler-Grenzen kann Rust die Spindel nicht bauen – dann die bisherige Fassung (Stopp-Knopf immer da)
  const tr = (k: string) => k;
  assert.equal(rustNow("ui_panel", { name: "spindlePanel", tx: {} }), null);
  assert.equal(panelHtml("spindlePanel", tr), PANELS_TS.spindlePanel(tr, {}));
  assert.ok(panelHtml("spindlePanel", tr).includes('id="sp-off"'));
  assert.equal(rustNow("ui_panel", { name: "nope", keys: true }), null);
});
