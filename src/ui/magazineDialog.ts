/** WERKZEUGMAGAZIN – Fenster: welche Werkzeuge liegen wo, und (Reihe) wie gewechselt wird. Rechnung: magazine.ts */
import { t, keysWithPrefix } from "../i18n/i18n";
import { rustOnly } from "../wasm/rustNow";
import { machine, MACHINE_EVENT } from "../machine";
import { getTools, toolLabel } from "../toolLibrary";
import { insertRackZone } from "../rackView";
import { drawingZero } from "../drawingZero";
import { cleanOutput, MAX_SLOTS, rackBox, rackRules, type Magazine } from "../magazine";
import { magazine, MAGAZINE_CHANGED, saveMagazine } from "../magazineStore";
import { atcBlocked, atcManual, onToolChange, toolChangeBusy, type AtcJob } from "../toolChange";
import { confirmSpindle, spindleKnown, spindleText } from "./magazineStart";
import { reportsInches } from "../units";
import { isMill } from "../machineMode";
import { loadRustUi } from "../rustUi";

let listening = false;
let paintOpen: (() => void) | null = null;

export function openMagazine(log: (s: string) => void) {
  if (!isMill()) return;
  void loadRustUi().then(ui => magazineRust(ui, log));
}

/** neuen Stand speichern – sofort in Rust (magazine.rs als WebAssembly), sonst im Fenster */
function put(next: Magazine) {
  const prev = magazine(), r = rustOnly<Magazine>("magazine_forget", { prev: JSON.parse(JSON.stringify(prev)), raw: JSON.parse(JSON.stringify(next ?? null)) }, "magazineForget", (x: unknown) => x, (x: any) => !!x && typeof x === "object" && Array.isArray(x.slots));
  saveMagazine(r);
}
function busyNow() { return toolChangeBusy() || machine.job.active; }
function rackState(m: Magazine) {
  const b = m.kind === "rack" ? atcBlocked() : { why: "" as const, n: 0 }, p = rackRules(m, { grbl: true, firmware: "", homed: true, inches: false, sensor: true }).problem;
  return { warn: !!(p.why || b.why), text: p.why ? "⚠ " + t("mag.why." + p.why, { n: p.n }) : b.why ? "⚠ " + t("mag.why." + b.why, { n: b.n }) : "✔ " + t("mag.ready") };
}

// Bedienung: das Fenster gibt das Feld selbst (data-g / data-s, Zeile tr[data-n]); Werte über
// feld.value, damit die Zoll-Schicht (unitFields) wie bisher umrechnet
function gChange(i: HTMLInputElement | HTMLSelectElement, log: (s: string) => void, paint: () => void) {
  if (toolChangeBusy()) { i.blur(); paint(); return; }
  const k = i.dataset.g!, cur: any = { ...magazine() };
  if (k === "open" || k === "close") { const c = cleanOutput(i.value); if (i.value.trim() && !c) log(t("mag.badOut")); cur[k] = c; }
  else if (k === "always" || k === "auto") cur[k] = (i as HTMLInputElement).checked;
  else if (i.tagName === "SELECT") cur[k] = i.value;
  else { const v = parseFloat(i.value); if (Number.isFinite(v)) cur[k] = v; }
  i.blur(); put(cur); paint();
}
function slotChange(n: number, f: (s: any) => any, paint: () => void) {
  if (toolChangeBusy()) { paint(); return; }
  const cur = magazine(); put({ ...cur, slots: cur.slots.map(s => s.n === n ? f({ ...s }) : s) }); paint();
}
function sChange(i: HTMLInputElement | HTMLSelectElement, paint: () => void) {
  const tr = i.closest<HTMLElement>("tr[data-n]")!, n = parseInt(tr.dataset.n!, 10), k = i.dataset.s!;
  i.blur();
  if (k === "toolId") { slotChange(n, s => ({ ...s, toolId: i.value }), paint); return; }
  // eine Stelle gilt erst, wenn alle drei Zahlen da sind
  const val = (a: string) => parseFloat(tr.querySelector<HTMLInputElement>(`[data-s="${a}"]`)!.value);
  const x = val("x"), y = val("y"), z = val("z");
  if ([x, y, z].every(Number.isFinite)) slotChange(n, s => ({ ...s, x, y, z, set: true }), paint);
}
function here(n: number, log: (s: string) => void, paint: () => void) {
  const homed = ((parseFloat(machine.settings.get("$22") ?? "") | 0) & 1) === 1 && machine.homeState !== "lost" && machine.homeState !== "pending";
  const why = !machine.connected || machine.protocol !== "grbl" ? "grbl" : !homed ? "home" : reportsInches(machine.settings.get("$13")) ? "inch" : "";
  if (why) { log(t("mag.why." + why, { n })); return; }
  if (machine.status.state !== "Idle" || toolChangeBusy()) { log(t("m.jogNotIdle", { s: machine.status.state })); return; }
  const [x, y, z] = machine.status.mpos.map(v => +v.toFixed(3));
  slotChange(n, s => ({ ...s, x, y, z, set: true }), paint);
  log(t("mag.hereDone", { n, x, y, z }));
}
function delSlot(n: number, paint: () => void) {
  if (toolChangeBusy()) return;
  const cur = magazine(); put({ ...cur, slots: cur.slots.filter(s => s.n !== n) }); paint();
}
function addSlot() {
  const cur = magazine(), n = cur.slots.length ? Math.max(...cur.slots.map(s => s.n)) + 1 : 1;
  put({ ...cur, slots: [...cur.slots, { n, toolId: "", x: 0, y: 0, z: 0, set: false, okGet: false, okPut: false }] });
}
function spindleChange(v: string) {
  saveMagazine({ ...magazine(), inSpindle: parseInt(v, 10) }); if (magazine().inSpindle >= 0) spindleKnown();
}
async function move(what: AtcJob, n: number, log: (s: string) => void, paint: () => void, close: () => void) {
  if (what !== "look") {
    const b = atcBlocked();
    if (b.why) { log(t("mag.why." + b.why, { n: b.n })); return; }
    if (!await confirmSpindle()) { paint(); return; }
  }
  close(); // oben muss „Stopp“ frei sein, solange sich etwas bewegt
  if (!await atcManual(what, n)) return;
  if (what !== "look") spindleKnown();
  openMagazine(log);
}
function listen() {
  if (listening) return;
  listening = true;
  window.addEventListener(MAGAZINE_CHANGED, () => paintOpen?.());
  window.addEventListener("cnc-language-changed", () => paintOpen?.());
  window.addEventListener(MACHINE_EVENT, (e: Event) => { const ty = (e as CustomEvent).detail?.type; if (ty && ty !== "status" && ty !== "text") paintOpen?.(); });
  onToolChange(() => paintOpen?.());
}

/** Alles, was das Rust-Fenster zeichnet – schon übersetzt und als Text */
function magModel() {
  const m = magazine(), busy = busyNow(), st = rackState(m), n = (v: number) => `${v}`;
  return {
    tx: Object.fromEntries([...keysWithPrefix("mag."), "rem.delete", "dlg.close"].map(k => [k, t(k)])),
    kind: m.kind, busy, hint: t("mag.hint." + m.kind),
    tools: getTools().map(x => ({ id: x.id, label: toolLabel(x) })),
    slots: m.slots.map(s => ({ n: s.n, toolId: s.toolId, x: s.set ? n(s.x) : "", y: s.set ? n(s.y) : "", z: s.set ? n(s.z) : "", set: s.set, okGet: s.okGet, okPut: s.okPut })),
    canAdd: m.slots.length < MAX_SLOTS,
    inSpindle: String(m.inSpindle), spOpts: m.slots.map(s => ({ v: String(s.n), label: spindleText(s.n) })),
    putOff: busy || m.inSpindle <= 0,
    open: m.open, close: m.close, always: m.always, auto: m.auto, entry: m.entry, dir: m.dir,
    nums: Object.fromEntries((["openS", "spinS", "slide", "zClear", "approach", "feedXY", "feedZ", "slow", "size", "top"] as const).map(k => [k, n(m[k])])),
    zoneOff: !rackBox(m, { x: 0, y: 0 }),
    shown: t(drawingZero() ? "mag.shown" : "mag.notShown"),
    stateWarn: st.warn, state: st.text,
  };
}

function magazineRust(ui: any, log: (s: string) => void) {
  let push: ((json: string) => void) | null = null;
  const close = () => { paintOpen = null; push = null; ui.close_magazine(); };
  const paint = () => {
    const ov = document.getElementById("mag-overlay"), act = document.activeElement as HTMLElement | null;
    if (ov && act && ov.contains(act) && act.tagName === "INPUT") return; // nicht unter dem Tippen wegziehen
    push?.(JSON.stringify(magModel()));
  };
  document.getElementById("mag-overlay")?.remove();
  ui.open_magazine(JSON.stringify(magModel()), {
    bind: (cb: (json: string) => void) => { push = cb; },
    g: (el: HTMLInputElement | HTMLSelectElement) => gChange(el, log, paint),
    s: (el: HTMLInputElement | HTMLSelectElement) => sChange(el, paint),
    act: (a: string, n: number) => {
      if (a === "here") here(n, log, paint);
      else if (a === "del") delSlot(n, paint);
      else if (a === "look" || a === "get") void move(a, n, log, paint, close);
    },
    add: () => addSlot(),
    zone: () => insertRackZone(log),
    put: () => void move("put", magazine().inSpindle, log, paint, close),
    spindle: (v: string) => spindleChange(v),
    close,
  });
  paintOpen = paint;
  listen();
}
