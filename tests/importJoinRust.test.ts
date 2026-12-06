// Import: joining open lines into outlines now happens in Rust (src-wasm/importjoin.rs, command import_join). It must
// give the same outlines, point for point and in the same order, with the same file keys and layers as the
// former TypeScript calculation (pinned in fixtures/importjoin-pinned.json.gz): squares cut into shuffled and reversed segments, gaps just inside
// and outside the tolerance, several lines meeting at one point (ties), duplicate and invalid points, closed paths,
// mixed layers, keys that sort differently in UTF-16 and UTF-8, and a big drawing with thousands of segments.
import "./rustGen.ts"; // loads the WebAssembly
import { test } from "node:test";
import assert from "node:assert/strict";
import { joinPaths, type ImpPath } from "../src/importers/common.ts";
import { pinned } from "./pinned.ts";

let seed = 7;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;

function drawing(nShapes: number, gap: number): ImpPath[] {
  const out: ImpPath[] = [];
  for (let s = 0; s < nShapes; s++) {
    const cx = rnd() * 500, cy = rnd() * 300, r = 1 + rnd() * 20, n = 3 + Math.floor(rnd() * 9);
    const pts = Array.from({ length: n }, (_, i) => ({ x: cx + r * Math.cos(i / n * 2 * Math.PI), y: cy + r * Math.sin(i / n * 2 * Math.PI) }));
    for (let i = 0; i < n; i++) {
      const a = pts[i], b = pts[(i + 1) % n];
      let seg = [{ x: a.x + (rnd() - 0.5) * gap, y: a.y }, { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, { ...b }];
      if (rnd() < 0.4) seg = seg.reverse();
      if (rnd() < 0.1) seg.splice(1, 0, { ...seg[1] });
      if (rnd() < 0.03) seg.push({ x: NaN, y: 1 });
      out.push({ pts: seg, closed: false, keys: [["h" + s + "_" + i, "😀" + i, "" + i][i % 3]], layer: ["0", "Ebene Ä", "", undefined][Math.floor(rnd() * 4)] as string | undefined });
    }
  }
  // shuffle
  for (let i = out.length - 1; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [out[i], out[j]] = [out[j], out[i]]; }
  return out;
}

test("import join from Rust equals the window's", () => {
  const star: ImpPath[] = [0, 1, 2, 3, 4].map(k => ({ pts: [{ x: 0, y: 0 }, { x: Math.cos(k), y: Math.sin(k) }], closed: false, keys: ["s" + k] }));
  const cases: ImpPath[][] = [
    drawing(5, 0), drawing(40, 0.012), drawing(40, 0.03), drawing(1500, 0.005), star,
    [{ pts: [{ x: 0, y: 0 }, { x: 5, y: 0 }, { x: 5, y: 5 }, { x: 0.004, y: 0.003 }], closed: false, layer: "L" }, { pts: [{ x: 1, y: 1 }, { x: 2, y: 1 }, { x: 2, y: 2 }], closed: true, keys: ["b", "a", "b"] }],
    [{ pts: [{ x: 1, y: 1 }], closed: false }, { pts: [{ x: 1, y: 1 }, { x: 1 + 1e-6, y: 1 }], closed: false }, { pts: [], closed: true }],
    [{ pts: [{ x: -0.000001, y: -0 }, { x: 3, y: 0 }], closed: false }, { pts: [{ x: 0, y: 0 }, { x: 0, y: -3 }], closed: false }, { pts: [{ x: 1e9, y: 1e9 }, { x: 1e9 + 0.005, y: 1e9 }], closed: false }],
    [],
  ];
  // only the answers are pinned (the drawings above are made the same way each run); compared through JSON like the file
  const wants = pinned<unknown[]>("importjoin");
  let n = 0;
  for (const c of cases) for (const tol of [0.01, 0.0001, 0.5]) {
    assert.deepEqual(JSON.parse(JSON.stringify(joinPaths(c, tol))), wants[n], `case ${n} tol ${tol}`);
    n++;
  }
  assert.equal(n, cases.length * 3);
});
