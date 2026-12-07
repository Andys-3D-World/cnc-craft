/**
 * DREHEN: Rohteil, Spindel, Bearbeitungen und Werkzeuge einstellen, mit Schnitt-Vorschau und Materialabtrag.
 * Ablauf: src-ui/lathh.rs, Fenster: src-ui/lathew.rs, gerechnet in lathe.rs (WebAssembly).
 * „Als Auftrag laden“ lädt nur – gestartet wird nie von selbst.
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { state } from "../main";
import { isLathe } from "../machineMode";
import { loadGcodeFromText } from "../machineStream";
import * as job from "../lathe/latheJob";
import { LatheView, latheScene } from "../lathe/latheView";
import { planMoves } from "../lathe/latheSim";
import { LATHE_MATERIALS, powerW, rpmFor } from "../lathe/turn";
import { latheToolForRust } from "../lathe/latheRust";
import { rustNow } from "../wasm/rustNow";
import { loadRustUi } from "../rustUi";
import { smallStart } from "../rustSmallPaint";

function host() {
  const { issueTexts, latheGcodeFromDesign, planFromDesign, saveLathe, setLatheSettings, setLatheTools } = job;
  return { t, keysWithPrefix, state, isLathe, loadGcodeFromText, issueTexts, latheGcodeFromDesign, planFromDesign, saveLathe, setLatheSettings, setLatheTools,
    get latheSettings() { return job.latheSettings; }, get latheTools() { return job.latheTools; },
    newView: (cv: HTMLCanvasElement) => new LatheView(cv), latheScene, planMoves, LATHE_MATERIALS, powerW, rpmFor, latheToolForRust, rustNow, smallStart, save, writeFile };
}

export async function openLatheDialog(log: (s: string) => void, onClose?: () => void) {
  await (await loadRustUi())?.lathe_dialog_open(host(), log, onClose);
}
