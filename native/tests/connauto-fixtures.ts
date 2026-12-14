// REFERENCE OF "HOME ON CONNECT" for the twin test of the native trial app (native/src/connauto.rs): runs the app's own
// decision src/connectHome.ts (autoHomeStep) on every combination of the inputs that matter.
//
//   node native/tests/connauto-fixtures.ts
// writes native/tests/fixtures/connauto-twins.json; `cd native && cargo test --release connauto` compares.
import { writeFileSync } from "node:fs";
import { autoHomeStep, type AutoHomeContext } from "../../src/connectHome.ts";

const out: (AutoHomeContext & { step: string })[] = [];
const bools = [false, true];
const s22 = [undefined, "0", "1"];
const states = ["", "Idle", "Alarm", "Alarm:1", "Run", "Hold:0", "Jog", "Home", "Door:1", "Check", "Sleep"];
for (const wanted of bools) for (const switched of bools) for (const grbl of bools) for (const connected of bools)
  for (const setting22 of s22) for (const state of states) for (const jobActive of bools) {
    const c: AutoHomeContext = { wanted, switched, grbl, connected, setting22, state, jobActive };
    out.push({ ...c, step: autoHomeStep(c) });
  }
writeFileSync(new URL("./fixtures/connauto-twins.json", import.meta.url), JSON.stringify(out) + "\n");
console.log(`connauto-twins.json: ${out.length} cases`);
