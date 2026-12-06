/** WERKZEUGMAGAZIN vor dem Start: Plätze prüfen, nachfragen, was in der Spindel steckt. Gestartet wird hier nie */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { getTools, toolLabel } from "../toolLibrary";
import { slotOf } from "../magazine";
import { rustNow } from "../wasm/rustNow";
import { magazine, rackOn, setInSpindle } from "../magazineStore";
import { atcBlocked, atcManual } from "../toolChange";
import { askChoice } from "./unsavedDialog";
import { rustUiNow } from "../rustUi";

/** Hat der Nutzer seit dem Verbinden bestätigt, was in der Spindel steckt? (von Hand getauscht sieht das Programm nicht) */
let sure = "";
window.addEventListener(MACHINE_EVENT, (e: Event) => {
  const type = (e as CustomEvent).detail?.type;
  if (type === "disconnected" || type === "welcome" || type === "switched") sure = "";
});

export function spindleText(n = magazine().inSpindle): string {
  if (n < 0) return t("mag.spUnknown");
  if (n === 0) return t("mag.spEmpty");
  const s = slotOf(magazine(), n), tl = getTools().find(x => x.id === s?.toolId);
  return t("mag.slotN", { n }) + (tl ? " · " + toolLabel(tl) : "");
}

/** true = der Nutzer bestätigt, was in der Spindel steckt */
export async function confirmSpindle(): Promise<boolean> {
  const key = `${machine.port}|${magazine().inSpindle}`;
  if (sure === key) return true;
  const r = await askChoice(t("mag.sureTitle"), t("mag.sureText", { what: spindleText() }), [
    { key: "no", label: t("mag.sureNo"), cancel: true }, { key: "yes", label: t("mag.sureYes"), primary: true }
  ]);
  if (r !== "yes") { setInSpindle(-1); return false; }
  if (`${machine.port}|${magazine().inSpindle}` !== key) return false;
  sure = key;
  return true;
}
/** Nach einem eigenen Wechsel weiß das Programm es wieder sicher */
export function spindleKnown() { sure = `${machine.port}|${magazine().inSpindle}`; }

/** Die Prüfung läuft in Rust (src-ui/startchkw.rs); was in der Spindel steckt (sure) und das Holen
 *  bleiben hier und werden über host gerufen. Wirft der Rust-Teil (oder fehlt er), startet der Job nicht. */
export async function magazineAllowsStart(lines: string[], firstTool: string, resume: boolean, log: (s: string) => void): Promise<boolean> {
  const host = {
    t, log, machine, rackOn, magazine, getTools, atcBlocked, atcManual, confirmSpindle, spindleKnown, askChoice,
    spindleText: () => spindleText(),
    magStart: (a: unknown) => rustNow("magazine_start", JSON.parse(JSON.stringify(a))),
  };
  try { return (await rustUiNow()!.magazine_allows_start(host, lines, firstTool, resume)) === true; } catch { log(`⛔ ${t("mag.err.noRust")}`); return false; }
}
