// Helper for the lathe tests (not a test itself): plan and G-code come only from Rust (src-tauri/src/lathe.rs), here as
// WebAssembly with the same job the app sends (latheRust.ts). planLathe/latheGcode keep the names the tests used for the
// former TypeScript planner; the plan remembers what it was made from, so latheGcode can ask Rust for the same job.
import "./rustGen.ts"; // loads the WebAssembly
import { rustNow } from "../src/wasm/rustNow.ts";
import { planFromRust, type RustLathePlan } from "../src/lathe/latheRust.ts";
import type { LatheJob, LatheOut, LathePlan, LatheTool, Pt } from "../src/lathe/turn.ts";

export interface PlanInput { job: LatheJob; tools: LatheTool[]; profile: Pt[][] }
const ask = <T>(op: string, args: object): T => {
  const r = rustNow<T>("lathe_set", { op, ...args });
  if (r === null) throw new Error(`lathe_set ${op}: no answer from Rust`);
  return r;
};
/** the tools a new program starts with (latheset.rs) – as they stand there, not cleaned */
export const DEFAULT_LATHE_TOOLS: LatheTool[] = ask("tools", { raw: null });
/** shape of the cutting edge (tool_shape in lathe.rs) */
export const shapeOf = (tool: LatheTool): { flat: number; nose: number; aL: number; aR: number } => rustNow("lathe_parts", { op: "shape", tool })!;
/** power for roughing in W (power_w in lathe.rs) */
export const powerW = (vc: number, ap: number, f: number, kc: number): number => Number(rustNow("lathe_parts", { op: "power", vc, ap, f, kc }));
const TEXT_KEYS = ["title", "mm", "abs", "feedMin", "g7", "g8", "off", "on", "spinUp", "tool", "hand", "handOff", "end", "op.face", "op.rough", "op.finish", "op.drill", "op.groove", "op.part"];
/** the job the app sends to lathe.rs, with a ready contour instead of drawn shapes */
export const latheRustJob = (job: LatheJob, tools: LatheTool[], profile: Pt[][], out: LatheOut, text: (k: string) => string, asc: (s: string) => string): Record<string, unknown> =>
  ask("job", { s: { job, out }, profile, tools: tools.map(t => ({ ...t, name: asc(t.name) })), texts: Object.fromEntries(TEXT_KEYS.map(k => [k, asc(text(k))])) });

const OUT: LatheOut = { xMode: "radius", xSign: 1, spindle: "auto", dir: "M3" };
const asc = (s: string) => s.replace(/[()]/g, "");
/** comments: the key, then the values the program puts in (tool and operation: number and name, speed: rpm) */
const tpl = (k: string) => (k === "tool" || k.startsWith("op.") ? `${k} {n} {name}` : k === "hand" || k === "on" ? `${k} {rpm}` : k);
const made = new WeakMap<LathePlan, PlanInput>();
/** comments as the simulation tests wrote them: tool and operation with „mit T<n> <name>“, the rest just the key */
export const simText = (k: string) => (k === "tool" || k.startsWith("op.") ? `${k} mit T{n} {name}` : k);

export function planLathe(input: PlanInput): LathePlan {
  const r = rustNow<RustLathePlan>("lathe_plan", { job: latheRustJob(input.job, input.tools, input.profile, OUT, tpl, asc) });
  if (!r) throw new Error("lathe_plan: no answer from Rust");
  const plan = planFromRust(r, input.job, input.tools);
  made.set(plan, input);
  return plan;
}

/** the program for a plan from planLathe (job may differ, as the tests pass it); "" when Rust gives none */
export function latheGcode(plan: LathePlan, job: LatheJob, out: LatheOut, text: (k: string) => string = tpl): string {
  const input = made.get(plan);
  if (!input) throw new Error("latheGcode: plan not made by planLathe");
  const r = rustNow<{ gcode: string | null }>("lathe_generate", { job: latheRustJob(job, input.tools, input.profile, out, text, asc) });
  if (!r) throw new Error("lathe_generate: no answer from Rust");
  return r.gcode ?? "";
}
