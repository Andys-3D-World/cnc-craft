// Helper for the lathe tests (not a test itself): plan and G-code come only from Rust (src-tauri/src/lathe.rs), here as
// WebAssembly with the same job the app sends (latheRust.ts). planLathe/latheGcode keep the names the tests used for the
// former TypeScript planner; the plan remembers what it was made from, so latheGcode can ask Rust for the same job.
import "./rustGen.ts"; // loads the WebAssembly
import { rustNow } from "../src/wasm/rustNow.ts";
import { latheRustJob, planFromRust, type RustLathePlan } from "../src/lathe/latheRust.ts";
import type { LatheJob, LatheOut, LathePlan, LatheTool, Pt } from "../src/lathe/turn.ts";

export interface PlanInput { job: LatheJob; tools: LatheTool[]; profile: Pt[][] }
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
