/**
 * WERKZEUG-BIBLIOTHEKEN AUS FUSION 360 EINLESEN (.tools / .json)
 *
 * Viele Werkzeug-Händler bieten ihre Fräser als Fusion-360-Bibliothek zum Herunterladen an.
 * Das Format ist offen lesbar: „.tools“ ist eine ZIP-Datei mit einer „tools.json“, „.json“ ist dieselbe Liste
 * ohne ZIP. Darin: { "data": [ { "type": "flat end mill", "unit": "millimeters", "description": …,
 *   "geometry": { DC, SFDM, LCF, OAL, NOF, RE, TA, SIG, TP, NT, "shoulder-length", "thread-profile-angle" … },
 *   "shaft": { "segments": [ { "lower-diameter" … } ] }, "start-values": { "presets": [ { name, n, v_f … } ] } } ] }
 * Übernommen werden Art, Maße, Schneiden, Steigung und die Schnittwerte – die zum eingestellten Material passen,
 * sonst die ersten; alle Vorlagen landen zusätzlich in der Notiz. Halter, Taster, Gewindebohrer & Co. werden
 * übersprungen. Alle Werte prüft danach toolLibrary.sanitize wie bei jedem Import.
 * (Fusion 360 ist eine Marke von Autodesk; CNC Craft liest nur das Dateiformat.)
 */
import { rustNow } from "./wasm/rustNow.ts";
import { unzipFiles } from "./zipRead.ts";

/** Liste lesen – nur in Rust (fusiontools.rs, sofort als WebAssembly; in der App fusionToolsRust.ts über die Brücke) */
function fusionNow(data: unknown, material: string): { isLibrary: boolean; tools: any[]; skipped: number } {
  let job: unknown;
  try { job = JSON.parse(JSON.stringify({ data: data ?? null, material })); } catch { return { isLibrary: false, tools: [], skipped: 0 }; }
  const r = rustNow<{ isLibrary: boolean; tools: any[]; skipped: number }>("fusion_tools_check", { job });
  if (!r || !Array.isArray(r.tools)) throw new Error("fusion_tools_check: Rust (WebAssembly) is not available");
  return r;
}

export interface FusionImport {
  tools: any[];      // Rohdaten im Format von MillingTool (noch nicht geprüft)
  skipped: number;   // Einträge, die keine passende Werkzeugart haben (Halter, Taster …)
}

/** Sieht der Inhalt nach einer Fusion-Bibliothek aus? */
export const isFusionLibrary = (data: any): boolean => fusionNow(data, "softwood").isLibrary;

/** Fusion-Liste -> Werkzeuge. material = eingestelltes Material (für die passenden Schnittwerte) */
export function fusionToTools(data: any, material = "softwood"): FusionImport {
  const r = fusionNow(data, material);
  return { tools: r.tools, skipped: r.skipped } as FusionImport;
}

/** Erste .json-Datei aus einer ZIP-Datei (.tools) als Text – entpackt in Rust (zipRead.ts, mit Obergrenze: eine winzige
 * präparierte Datei darf den Speicher nicht füllen). Wirft Error("lib-invalid"). */
export async function unzipJson(bytes: Uint8Array): Promise<string> {
  const max = 64 * 1024 * 1024;
  const got = await unzipFiles(bytes, n => /\.json$/i.test(n), { maxFiles: 1, maxFile: max, maxTotal: max }).catch(() => []);
  if (!got.length) throw new Error("lib-invalid");
  return new TextDecoder().decode(got[0].data);
}
