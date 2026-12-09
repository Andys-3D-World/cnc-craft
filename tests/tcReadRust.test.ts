// Laser-Testkarte ablesen: die Rechnungen kommen jetzt aus Rust (src-wasm/tcread.rs, Befehl tc_read; das Fenster
// src-ui/tcw.rs nutzt dieselbe Rechnung). Muss genau readCells, presetName, presetFromCell aus src/testCard.ts und
// formatScanText aus src/scanOffset.ts geben – auch bei Unsinn aus fremden Dateien (Texte, Listen, null, NaN, -0)
// und bei Namen mit Emoji und Sonderleerzeichen (UTF-16 wie JavaScript).
import "./rustGen.ts"; // lädt das WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { rustNow } from "../src/wasm/rustNow.ts";
import { type ReadCell } from "../src/testCard.ts";
import { formatScanText } from "../src/scanOffset.ts";
import { presetFromCell, presetName, readCells } from "./testCardRef.ts";

let seed = 5;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const pick = <T>(a: readonly T[]): T => a[Math.floor(rnd() * a.length)];
const NUMS: unknown[] = [0, -0, 1, 2, 3, 50, 99, 100, 101, 0.005, 0.01, 0.1, 10, 10.5, 800, 100000, 100001, 1e21, 1e-7, -1, NaN, Infinity, -Infinity,
  null, undefined, true, false, "", " 5 ", "0x1A", "1e2", ".5", "5.", "abc", "NaN", "Infinity", "\u{FEFF}3", "\u{85}3", "12px", [], [7], ["8"], [1, 2], [[3]], [null], {}, { a: 1 }];
const PANELS = ["engrave", "cut", "interval", "kerf", "scan", "focus"];
const STR = ["", "Pappel", "  Birke  ", "\u{3000}MDF\u{FEFF}", "\u{85}x\u{85}", "😀".repeat(40), "a".repeat(119) + "😀", "Ä<&>\"'", "x".repeat(200)];

/** so liest das Rust-Fenster die Formen (src-ui/jsval.rs): nur cardCell/laserOverride, wie JSON, NaN/Infinity als {"__n": …} */
const toRust = (shapes: any[]) => JSON.parse(JSON.stringify(shapes.map(s => ({ cardCell: s?.cardCell, laserOverride: s?.laserOverride })),
  (_k, v) => typeof v === "number" && !Number.isFinite(v) ? { __n: String(v) } : v));
const codes = (s: string) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const fromCodes = (a: number[]) => String.fromCharCode(...a);
/** Wie die Zelle nach JSON aussieht (-0 wird 0, fehlende Felder fehlen) */
const plain = (c: ReadCell) => JSON.parse(JSON.stringify(c));

function randomShape(): any {
  if (rnd() < 0.05) return pick([null, undefined, 3, "x", []]);
  const cc = rnd() < 0.05 ? pick([null, 0, "", "engrave", [], true]) : {
    p: rnd() < 0.9 ? pick(PANELS) : pick([1, null, ["engrave"]]),
    r: rnd() < 0.8 ? Math.floor(rnd() * 4) : pick(NUMS), c: rnd() < 0.8 ? Math.floor(rnd() * 5) : pick(NUMS),
    ...(rnd() < 0.6 ? { v: rnd() < 0.6 ? Math.round(rnd() * 300) / 1000 : pick(NUMS) } : {}),
  };
  const lo = rnd() < 0.05 ? pick([null, 0, "x", [], false]) : {
    power: rnd() < 0.8 ? Math.round(rnd() * 100) : pick(NUMS), speed: rnd() < 0.8 ? 100 + Math.round(rnd() * 5000) : pick(NUMS),
    interval: rnd() < 0.8 ? pick([0.05, 0.1, 0.2]) : pick(NUMS), air: pick([true, false, "true", 1, undefined]),
    ...(rnd() < 0.5 ? { scanMm: rnd() < 0.7 ? Math.round((rnd() - 0.5) * 4000) / 10000 : pick(NUMS) } : {}),
    ...(rnd() < 0.3 ? { zOff: pick(NUMS) } : {}),
  };
  return { cardCell: cc, laserOverride: lo, id: "s" + Math.floor(rnd() * 1000) };
}

test("test card cells, preset name and scan text from Rust equal the window's", () => {
  let cellsSeen = 0;
  for (let i = 0; i < 3000; i++) {
    const shapes = Array.from({ length: Math.floor(rnd() * 25) }, randomShape);
    const cards = toRust(shapes);
    for (const panel of PANELS) {
      const want = readCells(shapes, panel);
      const got = rustNow<{ cells: unknown[] }>("tc_read", { cards, panel })?.cells;
      assert.deepEqual(JSON.parse(JSON.stringify(got)), want.map(plain), `case ${i} ${panel}`);
      cellsSeen += want.length;
      for (const cell of want.slice(0, 3)) {
        const m = pick(STR), th = pick([0, -0, 3, 2.5, 0.1 + 0.2, -1, 1e21, 1e-7]), k = pick(["Gravur", "Cut", "", "😀 x"]);
        const name = presetName(m, th, k, cell);
        assert.equal(fromCodes(rustNow<{ name: number[] }>("tc_read", { name: { m: codes(m), t: th, k: codes(k), cell: plain(cell) } })!.name), name);
        // Material der Vorlage: trim + slice(0, 60) wie presetFromCell(…, { material: matInput.value.trim() })
        const pre = presetFromCell(cell, "engrave", { material: m.trim(), thickness: th }, name, "n");
        assert.equal(fromCodes(rustNow<{ mat: number[] }>("tc_read", { mat: codes(m) })!.mat), pre.material);
        for (const kind of ["grid", "interval", "kerf", "scan"]) {
          const lab = rustNow<{ text: string; head: string; tint: string }>("tc_read", { label: kind, cell: plain(cell) })!;
          const T = kind === "grid" ? [`${cell.power}`, `${cell.speed}`, (0.1 + 0.8 * cell.power / 100).toFixed(2)]
            : kind === "interval" ? [`${cell.v ?? cell.interval}`, "", "0.45"]
              : kind === "kerf" ? [`${cell.v}`, "", "0.30"] : [`${cell.scanMm}`, `${cell.speed}`, "0.30"];
          assert.deepEqual([lab.text, lab.head, lab.tint], T);
        }
      }
    }
    const pts = Array.from({ length: Math.floor(rnd() * 4) }, () => ({ speed: pick([100, 1000, 2500.5]), mm: pick([0, -0, 0.12345, -0.0005, 0.0005, 1.0005, -0.1235, 0.30000000000000004, 12]) }));
    assert.equal(rustNow<{ text: string }>("tc_read", { scan: pts.map(p => [p.speed, p.mm]) })?.text, formatScanText(pts));
  }
  assert.ok(cellsSeen > 5000, `${cellsSeen} cells`);
});
