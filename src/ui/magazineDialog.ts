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
import { esc } from "../setupSheet";
import { isMill } from "../machineMode";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

let listening = false;
let paintOpen: (() => void) | null = null;

export function openMagazine(log: (s: string) => void) {
  if (!isMill()) return;
  if (!options.rust2d) { magazineTs(log); return; }
  void loadRustUi().then(ui => {
    // Schalter inzwischen aus oder Rust fehlt: das bisherige Fenster
    if (!ui?.open_magazine || !options.rust2d) { magazineTs(log); return; }
    magazineRust(ui, log);
  });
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

// Bedienung – gleich für beide Fenster: sie bekommen das Feld selbst (data-g / data-s, Zeile tr[data-n]); Werte über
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

/** Alles, was das Rust-Fenster zeichnet – schon übersetzt und als Text, wie es im bisherigen Fenster stand */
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

function magazineTs(log: (s: string) => void) {
  document.getElementById("mag-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "mag-overlay";
  ov.className = "dlg-overlay";
  document.body.appendChild(ov);
  const close = () => { paintOpen = null; ov.remove(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });

  const row = (label: string, input: string, tipKey = "") => `<label class="dlg-row"${tipKey ? ` title="${esc(t(tipKey))}"` : ""}><span>${esc(label)}</span>${input}</label>`;
  const num = (key: string, v: number, unit: string, step = "1") => `<span class="dlg-num"><input type="number" step="${step}" data-g="${key}" value="${v}"${unit === "mm" || unit === "mm/min" ? "" : ' data-unit="none"'}><em>${unit}</em></span>`;
  const sel = (key: string, v: string, list: [string, string][]) => `<select data-g="${key}">${list.map(([k, l]) => `<option value="${k}"${k === v ? " selected" : ""}>${esc(l)}</option>`).join("")}</select>`;

  const paint = () => {
    const m = magazine(), rack = m.kind === "rack", tools = getTools();
    const act = document.activeElement as HTMLElement | null;
    if (act && ov.contains(act) && act.tagName === "INPUT" && ov.dataset.ready) return; // nicht unter dem Tippen wegziehen
    ov.dataset.ready = "1";
    const st = rackState(m), busy = busyNow();
    const scroll = ov.querySelector(".dlg-box")?.scrollTop || 0;
    ov.innerHTML = `
    <div class="dlg-box mag-dlg" role="dialog" style="width:min(900px, calc(100vw - 32px));max-height:92vh;overflow:auto;">
      <h3>🔧 ${esc(t("mag.title"))}</h3>
      ${row(t("mag.kind"), sel("kind", m.kind, [["off", t("mag.kind.off")], ["hand", t("mag.kind.hand")], ["rack", t("mag.kind.rack")]]))}
      <div class="dlg-hint">${esc(t("mag.hint." + m.kind))}</div>
      ${rack ? `<div class="dlg-hint" style="color:var(--color-warning);">⚠ ${esc(t("mag.warn"))}</div>` : ""}
      ${m.kind === "off" ? "" : `
      <div style="overflow-x:auto;"><table class="mag-table"><thead><tr><th>${esc(t("mag.slot"))}</th><th>${esc(t("mag.tool"))}</th>${rack ? `<th>X</th><th>Y</th><th>Z</th><th></th><th>${esc(t("mag.tested"))}</th><th></th>` : ""}<th></th></tr></thead><tbody>
      ${m.slots.map(s => `<tr data-n="${s.n}">
        <td><b>${s.n}</b></td>
        <td><select data-s="toolId"><option value="">${esc(t("mag.empty"))}</option>${tools.map(x => `<option value="${esc(x.id)}"${x.id === s.toolId ? " selected" : ""}>${esc(toolLabel(x))}</option>`).join("")}</select></td>
        ${rack ? `${(["x", "y", "z"] as const).map(a => `<td><input type="number" step="0.01" data-unit="mm" data-s="${a}" value="${s.set ? s[a] : ""}"></td>`).join("")}
        <td><button type="button" class="btn-secondary btn-compact" data-a="here" title="${esc(t("mag.hereTip"))}">📍</button></td>
        <td title="${esc(t("mag.testedTip"))}">${s.okGet ? "✔" : "–"} / ${s.okPut ? "✔" : "–"}</td>
        <td style="white-space:nowrap;"><button type="button" class="btn-secondary btn-compact" data-a="look"${busy || !s.set ? " disabled" : ""} title="${esc(t("mag.lookTip"))}">${esc(t("mag.look"))}</button>
          <button type="button" class="btn-secondary btn-compact" data-a="get"${busy || !s.set ? " disabled" : ""}>${esc(t("mag.get"))}</button></td>` : ""}
        <td><button type="button" class="btn-secondary btn-compact" data-a="del" title="${esc(t("rem.delete"))}">🗑</button></td></tr>`).join("")}
      </tbody></table></div>
      <div class="dlg-buttons" style="justify-content:flex-start;"><button type="button" class="btn-secondary" id="mag-add"${m.slots.length >= MAX_SLOTS ? " disabled" : ""}>➕ ${esc(t("mag.add"))}</button></div>`}
      ${rack ? `
      <div class="mag-cols"><div>
        ${row(t("mag.inSpindle"), `<select id="mag-spindle"><option value="-1">${esc(t("mag.spUnknown"))}</option><option value="0">${esc(t("mag.spEmpty"))}</option>${m.slots.map(s => `<option value="${s.n}">${esc(spindleText(s.n))}</option>`).join("")}</select>`)}
        <button type="button" class="btn-secondary btn-compact" id="mag-put"${busy || m.inSpindle <= 0 ? " disabled" : ""}>${esc(t("mag.put"))}</button>
        ${row(t("mag.open"), `<input type="text" data-g="open" value="${esc(m.open)}" placeholder="M64 P0" style="width:110px;">`, "mag.outTip")}
        ${row(t("mag.close"), `<input type="text" data-g="close" value="${esc(m.close)}" placeholder="M65 P0" style="width:110px;">`, "mag.outTip")}
        ${row(t("mag.openS"), num("openS", m.openS, "s", "0.1"))}
        ${row(t("mag.spinS"), num("spinS", m.spinS, "s"), "mag.spinTip")}
        <label class="dlg-row" title="${esc(t("mag.alwaysTip"))}"><span>${esc(t("mag.always"))}</span><input type="checkbox" data-g="always"${m.always ? " checked" : ""} style="width:auto;"></label>
        <label class="dlg-row" title="${esc(t("mag.autoTip"))}"><span>${esc(t("mag.auto"))}</span><input type="checkbox" data-g="auto"${m.auto ? " checked" : ""} style="width:auto;"></label>
      </div><div>
        ${row(t("mag.entry"), sel("entry", m.entry, [["top", t("mag.entry.top")], ["fork", t("mag.entry.fork")]]))}
        ${m.entry === "fork" ? row(t("mag.dir"), sel("dir", m.dir, [["x+", "X+"], ["x-", "X−"], ["y+", "Y+"], ["y-", "Y−"]]), "mag.dirTip") + row(t("mag.slide"), num("slide", m.slide, "mm")) : ""}
        ${row(t("mag.zClear"), num("zClear", m.zClear, "mm", "0.5"), "mag.zClearTip")}
        ${row(t("mag.approach"), num("approach", m.approach, "mm"), "mag.approachTip")}
        ${row(t("mag.feedXY"), num("feedXY", m.feedXY, "mm/min", "100"))}
        ${row(t("mag.feedZ"), num("feedZ", m.feedZ, "mm/min", "50"))}
        ${row(t("mag.slow"), num("slow", m.slow, "mm/min", "10"))}
      </div></div>
      <div class="mag-cols"><div>${row(t("mag.size"), num("size", m.size, "mm"), "mag.sizeTip")}</div><div>${row(t("mag.top"), num("top", m.top, "mm"), "mag.topTip")}</div></div>
      <div class="dlg-buttons" style="justify-content:flex-start;"><button type="button" class="btn-secondary" id="mag-zone"${rackBox(m, { x: 0, y: 0 }) ? "" : " disabled"} title="${esc(t("mag.zoneTip"))}">${esc(t("mag.zone"))}</button></div>
      <div class="dlg-hint">${esc(t(drawingZero() ? "mag.shown" : "mag.notShown"))}</div>
      <div class="dlg-hint" id="mag-state" style="${st.warn ? "color:var(--color-warning);" : "color:var(--color-success);"}">${esc(st.text)}</div>
      <div class="dlg-hint">${esc(t("mag.order"))}</div>` : ""}
      <div class="dlg-buttons"><button type="button" class="btn-primary" id="mag-close" style="margin-left:auto;">${esc(t("dlg.close"))}</button></div>
    </div>`;
    ov.querySelector(".dlg-box")!.scrollTop = scroll;
    const spSel = ov.querySelector<HTMLSelectElement>("#mag-spindle");
    if (spSel) { spSel.value = String(m.inSpindle); spSel.disabled = busy; spSel.onchange = () => spindleChange(spSel.value); }
    ov.querySelector<HTMLElement>("#mag-close")!.onclick = close;
    ov.querySelector<HTMLElement>("#mag-add")?.addEventListener("click", () => addSlot());
    ov.querySelector<HTMLElement>("#mag-zone")?.addEventListener("click", () => insertRackZone(log));
    ov.querySelector<HTMLElement>("#mag-put")?.addEventListener("click", () => void move("put", magazine().inSpindle, log, paint, close));
    ov.querySelectorAll<HTMLInputElement | HTMLSelectElement>("[data-g]").forEach(i => i.addEventListener("change", () => gChange(i, log, paint)));
    ov.querySelectorAll<HTMLElement>("tr[data-n]").forEach(tr => {
      const n = parseInt(tr.dataset.n!, 10);
      tr.querySelectorAll<HTMLInputElement | HTMLSelectElement>("[data-s]").forEach(i => i.addEventListener("change", () => sChange(i, paint)));
      tr.querySelector('[data-a="here"]')?.addEventListener("click", () => here(n, log, paint));
      tr.querySelector('[data-a="look"]')?.addEventListener("click", () => void move("look", n, log, paint, close));
      tr.querySelector('[data-a="get"]')?.addEventListener("click", () => void move("get", n, log, paint, close));
      tr.querySelector('[data-a="del"]')?.addEventListener("click", () => delSlot(n, paint));
    });
  };
  paintOpen = paint;
  listen();
  paint();
}
