// REFERENCE OF labelLoops() (src/materialGrid.ts) for the twin test of the native trial app (native/src/gens/test_card.rs).
// labelLoops puts the traced lines of a test card label at its place (left/right/centre, turned by 90° when rot).
// The inputs come from a fixed number sequence (no random numbers, no time), so the file is the same on every run.
//
// Make the fixture (node 23.6+ runs .ts directly):
//   node native/tests/labelloops-fixtures.ts
// writes native/tests/fixtures/labelloops-twins.json; `cd native && cargo test --release label_loops` compares bit for bit.
import { writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { labelLoops, type GridLabel } from "../../src/materialGrid.ts";

// fixed sequence (xorshift32) -> numbers with many digits, some negative
let s = 0x2545f491;
const next = () => {
  s ^= s << 13; s >>>= 0;
  s ^= s >>> 17;
  s ^= s << 5; s >>>= 0;
  return s / 4294967296;
};
const num = (lo: number, hi: number) => lo + (hi - lo) * next();

const cases: { name: string; lb: GridLabel; tr: { loops: { x: number; y: number }[][]; width: number; height: number }; want: { x: number; y: number }[][] }[] = [];
const aligns: GridLabel["align"][] = ["left", "right", "center"];
const rots: (boolean | undefined)[] = [undefined, false, true];
let k = 0;
for (const align of aligns) {
  for (const rot of rots) {
    for (let rep = 0; rep < 4; rep++) {
      const nLoops = rep === 0 ? 0 : 1 + Math.floor(next() * 5);
      const width = num(0.5, 60), height = num(0.5, 12);
      const loops = Array.from({ length: nLoops }, () => Array.from({ length: 2 + Math.floor(next() * 7) }, () => ({ x: num(-0.2, width + 0.2), y: num(-1, height + 1) })));
      const lb: GridLabel = { text: `L${k}`, x: num(-20, 180), y: num(-20, 160), align };
      if (rot !== undefined) lb.rot = rot;
      const tr = { loops, width, height };
      cases.push({ name: `${align}-${rot}-${rep}`, lb, tr, want: labelLoops(lb, tr) });
      k++;
    }
  }
}
// whole numbers and halves as on a real card (cell 6 mm, label height 2 mm)
cases.push({ name: "card-like", lb: { text: "100", x: 12, y: 3.5, align: "center", rot: true }, tr: { loops: [[{ x: 0, y: 0 }, { x: 1.2, y: 2 }, { x: 2.4, y: 0 }]], width: 2.4, height: 2 },
  want: labelLoops({ text: "100", x: 12, y: 3.5, align: "center", rot: true }, { loops: [[{ x: 0, y: 0 }, { x: 1.2, y: 2 }, { x: 2.4, y: 0 }]], width: 2.4, height: 2 }) });

const out = resolve(dirname(fileURLToPath(import.meta.url)), "fixtures/labelloops-twins.json");
writeFileSync(out, JSON.stringify(cases) + "\n");
console.log(`${cases.length} cases -> ${out}`);
