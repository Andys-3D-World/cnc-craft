// Laser and plasma G-code for the tests: the real jobs (src/laserJob.ts, src/plasmaJob.ts), G-code from Rust (WebAssembly).
// Import it dynamically, after registerHooks – the jobs import without file endings (as under Vite).
import { rustNow, rustNowBin } from "../src/wasm/rustNow.ts";
import { laserBody, laserJob } from "../src/laserJob.ts";
import { plasmaJob } from "../src/plasmaJob.ts";
import { t } from "../src/i18n/i18n.ts";

type Out = { gcode: string | null; warnings: string[] };
type OnPlan = (input: unknown, plan: unknown) => void;
const texts = (w: { key: string; p: [string, string][] }[]) => w.map(x => t(x.key, Object.fromEntries(x.p)));

export function generateLaserGcode(shapes: any[], onPlan?: OnPlan): Out {
  if (!shapes.length) return { gcode: null, warnings: [] };
  const job = laserJob(shapes, onPlan) as any;
  if ("no" in job) throw new Error("laser G-code: " + job.no);
  const r = rustNowBin("laser_generate", laserBody(job));
  if (!r || typeof r.head?.gcode !== "string") throw new Error("laser G-code: no answer from Rust (WebAssembly)");
  return { gcode: r.head.gcode, warnings: texts(r.head.warnings as any) };
}

/** only fold lines: no program, one note */
export function generatePlasmaGcode(shapes: any[], onPlan?: OnPlan): Out {
  const folds = shapes.filter(s => s.foldLine).length;
  if (folds === shapes.length) return { gcode: null, warnings: folds ? [t("fold.plasmaSkipped", { n: folds })] : [] };
  const job = plasmaJob(shapes, onPlan) as any;
  if ("no" in job) throw new Error("plasma G-code: " + job.no);
  const r = rustNow<{ gcode: string | null; warnings: any[] }>("plasma_generate", { job });
  if (!r || !Array.isArray(r.warnings)) throw new Error("plasma G-code: no answer from Rust (WebAssembly)");
  return { gcode: r.gcode, warnings: texts(r.warnings) };
}
