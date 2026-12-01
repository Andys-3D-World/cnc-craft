// G-code of the shapes from Rust only (src/gcodeRust.ts, used by generateGcodeFull in cam.ts): in the app Rust's answer
// is used; when the job cannot be built, Rust fails or the answer is not usable, there is no G-code but a message.
import { test } from "node:test";
import assert from "node:assert/strict";

let handler: (cmd: string, args: any) => Promise<unknown> = async () => { throw new Error("no handler"); };
(globalThis as any).window = { __TAURI_INTERNALS__: { invoke: (cmd: string, args: any) => handler(cmd, args), transformCallback: () => 0 } };
const { askRust, gcodeInApp } = await import("../src/gcodeRust.ts");

test("G-code from Rust: the answer is used, with the job as asked", async () => {
  assert.equal(gcodeInApp(), true);
  handler = async (cmd, args) => { assert.equal(cmd, "millgcode_make"); assert.deepEqual(args, { job: { a: 1 } }); return { gcode: "G21\nG0 Z5", warnings: [] }; };
  const a = await askRust<{ gcode: string }>("millgcode_make", { a: 1 }, j => ({ job: j }), r => r.gcode.length > 0);
  assert.equal(a.ok, true);
  assert.equal(a.ok && a.r.gcode, "G21\nG0 Z5");
});

test("G-code from Rust: no job, an error, no answer or an unusable answer – not ok, with the reason", async () => {
  let asked = 0;
  handler = async () => { asked++; return { gcode: "x" }; };
  const noJob = await askRust("laser_generate", { no: "image still loading" }, j => j);
  assert.deepEqual(noJob, { ok: false, no: "image still loading" });
  assert.equal(asked, 0, "Rust is not asked without a job");
  handler = async () => { throw new Error("shape arc / thread is not in this stage"); };
  const err = await askRust("millgcode_make", { a: 1 }, j => ({ job: j }));
  assert.equal(err.ok, false);
  assert.match(!err.ok ? err.no : "", /not in this stage/);
  handler = async () => null;
  assert.equal((await askRust("plasma_generate", { a: 1 }, j => ({ job: j }))).ok, false);
  handler = async () => ({ gcode: "   " });
  assert.equal((await askRust<{ gcode: string }>("laser_generate", { a: 1 }, j => j, r => r.gcode.trim() !== "")).ok, false);
});

test("steps after the G-code: written once, answered by the window or by Rust; strict = no stand-in", async () => {
  const { runPostSync, runPostRust, RustRefused } = await import("../src/camPost.ts");
  // two steps: the second gets what the first gave
  function* steps(g: string) {
    const a: { gcode: string } = yield { cmd: "post_arcfit", args: { gcode: g }, ts: () => ({ gcode: g + "|fit-ts" }) };
    const b: { gcode: string } = yield { cmd: "post_keepouts", args: { gcode: a.gcode }, ts: () => ({ gcode: a.gcode + "|zones-ts" }) };
    return b.gcode;
  }
  assert.equal(runPostSync(steps("G")), "G|fit-ts|zones-ts");

  const asked: string[] = [];
  handler = async (cmd, args) => { asked.push(cmd); return { gcode: args.gcode + "|" + cmd + "-rust" }; };
  assert.equal(await runPostRust(steps("G")), "G|post_arcfit-rust|post_keepouts-rust");
  assert.deepEqual(asked, ["post_arcfit", "post_keepouts"]);

  // Rust fails at one step: the window does that one, Rust the next
  const fell: string[] = [];
  handler = async (cmd, args) => { if (cmd === "post_arcfit") throw new Error("gone"); return { gcode: args.gcode + "|" + cmd + "-rust" }; };
  assert.equal(await runPostRust(steps("G"), cmd => fell.push(cmd)), "G|fit-ts|post_keepouts-rust");
  assert.deepEqual(fell, ["post_arcfit"]);

  // strict (the lathe): no stand-in from the window, the reason comes back
  await assert.rejects(runPostRust(steps("G"), () => {}, true), (e: unknown) => e instanceof RustRefused && e.cmd === "post_arcfit" && /gone/.test(e.why));
});

test("the message when Rust cannot: image still loading, not a number, else the reason without foreign characters", async () => {
  const { refusalText } = await import("../src/gcodeRust.ts");
  const t = (key: string, p?: Record<string, string | number>) => key + (p ? " " + JSON.stringify(p) : "");
  assert.equal(refusalText("an image is not loaded yet", t), "gcw.imageLoading");
  assert.equal(refusalText("a value is not a number", t), "gcw.notNumber");
  const other = refusalText("mode <b>weird</b>", t);
  assert.equal(other, 'gcw.rustNo {"why":"mode bweird/b"}');
});
