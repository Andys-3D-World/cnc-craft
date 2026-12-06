/** WERKZEUGMAGAZIN vor dem Start: Plätze prüfen, nachfragen, was in der Spindel steckt. Gestartet wird hier nie */
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { getTools, toolLabel } from "../toolLibrary";
import { slotOf } from "../magazine";
import { rustNow } from "../wasm/rustNow";
import { magazine, rackOn, setInSpindle } from "../magazineStore";
import { atcBlocked, atcManual } from "../toolChange";
import { askChoice } from "./unsavedDialog";
import { options } from "../editor/editorState";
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

/** Schalter „Rust“: die Prüfung läuft in Rust (src-ui/startchkw.rs); was in der Spindel steckt (sure) und das Holen
 *  bleiben hier und werden über host gerufen. Wirft der Rust-Teil, startet der Job nicht. Ohne Rust: magazineAllowsStartTs */
export async function magazineAllowsStart(lines: string[], firstTool: string, resume: boolean, log: (s: string) => void): Promise<boolean> {
  const ui = options.rust2d ? rustUiNow() : null;
  if (!ui?.magazine_allows_start) return magazineAllowsStartTs(lines, firstTool, resume, log);
  const host = {
    t, log, machine, rackOn, magazine, getTools, atcBlocked, atcManual, confirmSpindle, spindleKnown, askChoice,
    spindleText: () => spindleText(),
    magStart: (a: unknown) => rustNow("magazine_start", JSON.parse(JSON.stringify(a))),
  };
  try { return (await ui.magazine_allows_start(host, lines, firstTool, resume)) === true; } catch { log(`⛔ ${t("mag.err.noRust")}`); return false; }
}

export async function magazineAllowsStartTs(lines: string[], firstTool: string, resume: boolean, log: (s: string) => void): Promise<boolean> {
  if (!rackOn() || machine.protocol !== "grbl") return true;
  const m = magazine(), tools = getTools();
  // only Rust reads the tool numbers and finds the slots (magazine.rs, magazine_start as WebAssembly); without an answer
  // the job does not start
  const ids = tools.map(x => x.id), find = !resume && firstTool ? firstTool : "";
  const r = rustNow<{ nums: number[]; first: number | null; slots: (number | null)[] }>("magazine_start", JSON.parse(JSON.stringify({ m, text: lines.join("\n"), first: find, ids })));
  if (!r || !Array.isArray(r.nums) || !r.nums.every((n: number) => Number.isInteger(n) && n >= 0) || !(r.first === null || Number.isInteger(r.first))
    || !Array.isArray(r.slots) || r.slots.length !== r.nums.length) { log(`⛔ ${t("mag.err.noRust")}`); return false; }
  const nums = r.nums, first = r.first === null ? null : { n: r.first };
  if (!nums.length && (!first || first.n === m.inSpindle)) return true;
  const hand = async (text: string) => (await askChoice(t("mag.title"), text, [
    { key: "no", label: t("dlg.cancel"), cancel: true, primary: true }, { key: "hand", label: t("mag.byHand") }
  ])) === "hand";
  const missing = nums.filter((n: number, i: number) => !n || r.slots[i] === null);
  if (missing.length) return hand(t("mag.missing", { list: missing.map(n => (n ? "T" + n + (tools[n - 1] ? " " + tools[n - 1].name : "") : "T?")).join(", ") }));
  const b = atcBlocked();
  if (b.why) return hand(t("mag.why." + b.why, { n: b.n }));
  if (!await confirmSpindle()) { log(t("mag.why.spindle")); return false; }
  if (first && first.n !== magazine().inSpindle) {
    const r = await askChoice(t("mag.title"), t("mag.firstAsk", { tool: tools.find(x => x.id === firstTool)?.name || "?", n: first.n, now: spindleText() }), [
      { key: "no", label: t("dlg.cancel"), cancel: true }, { key: "get", label: t("mag.firstGet"), primary: true }
    ]);
    if (r === "get" && await atcManual("get", first.n)) { spindleKnown(); log(t("mag.firstDone")); }
    return false; // Start ist immer ein eigener Klick
  }
  return true;
}
