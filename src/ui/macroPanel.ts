/**
 * MAKRO-KNÖPFE im Reiter „Maschine“ und der Fenster zum Bearbeiten.
 * Namen und G-Code kommen nur per textContent/value ins Fenster, nie als HTML.
 * Beim ersten Ausführen (und nach jeder Änderung des Inhalts) zeigt ein Fenster, was gesendet wird.
 */
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeFile, readTextFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { machine, MACHINE_EVENT } from "../machine";
import { Macro, MACRO_MAX, MACRO_NAME_MAX, macroLines, macroProblem, macroBlock, sanitizeMacros, buildMacroFile, parseMacroFile } from "../macros";
import { macroRunning, runningMacroId, runMacro, cancelMacro } from "../macroRun";
import { toolChangeBusy } from "../toolChange";
import { probeRunning } from "../probe";
import { askChoice } from "./unsavedDialog";
import { loadRustUi } from "../rustUi";
import { panelHtml } from "./panelTpl";

const KEY = "cnc_craft_macros";
const newId = () => "mc" + Date.now().toString(36) + Math.random().toString(36).slice(2, 7);
let log: (s: string) => void = () => {};

function load(): Macro[] {
  try { return sanitizeMacros(JSON.parse(localStorage.getItem(KEY) || "[]"), false, newId); } catch { return []; }
}
function store(list: Macro[]) {
  try { localStorage.setItem(KEY, JSON.stringify(list)); } catch { /* Speicher voll oder gesperrt */ }
}

// HTML aus Rust (src-wasm/panels.rs), Vorlage und Ersatz in panelTpl.ts
export function macroPanelHtml(): string {
  return panelHtml("macroPanel", t);
}

function blocked() {
  return macroBlock({
    connected: machine.connected, state: machine.status.state, jobActive: machine.job.active,
    busy: toolChangeBusy() || probeRunning()
  });
}

function render() {
  const box = document.getElementById("macro-buttons");
  const empty = document.getElementById("macro-empty");
  if (!box) return;
  const list = load();
  box.replaceChildren();
  list.forEach(m => box.appendChild(makeButton(m)));
  if (empty) empty.style.display = list.length ? "none" : "";
  update();
}

function makeButton(m: Macro): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "btn-secondary macro-btn";
  b.dataset.macro = m.id;
  b.textContent = m.name;
  b.title = macroLines(m.gcode).join("\n"); // zeigt immer, was der Knopf schickt
  b.addEventListener("click", () => { void click(m.id); });
  return b;
}

/** Sperren und Abbrechen-Anzeige, ohne die Knöpfe neu zu bauen */
function update() {
  const why = blocked();
  const run = runningMacroId();
  document.querySelectorAll<HTMLButtonElement>(".macro-btn").forEach(b => {
    const mine = b.dataset.macro === run;
    b.disabled = run ? !mine : why !== "";
    b.classList.toggle("m-attention", mine);
    const label = load().find(x => x.id === b.dataset.macro)?.name ?? "";
    b.textContent = mine ? `■ ${label}` : label;
  });
  const edit = document.getElementById("macro-edit") as HTMLButtonElement | null;
  if (edit) edit.disabled = macroRunning();
}

async function click(id: string) {
  if (runningMacroId() === id) { await cancelMacro(log); return; }
  if (macroRunning()) return;
  const why = blocked();
  if (why) { log(t("macro.block." + why)); return; }
  const list = load();
  const m = list.find(x => x.id === id);
  if (!m) return;
  const { problem, line } = macroProblem(m.gcode);
  if (problem) { log(t("macro.err." + problem, { line, name: m.name })); return; }
  if (!m.confirmed) {
    const lines = macroLines(m.gcode);
    const ok = await askChoice(t("macro.confirmTitle", { name: m.name }), `${t("macro.confirmText")}\n\n${lines.join("\n")}`, [
      { key: "cancel", label: t("dlg.cancel"), cancel: true },
      { key: "run", label: t("macro.confirmRun"), primary: true }
    ]);
    if (ok !== "run") return;
    // Während das Fenster offen war, kann sich alles geändert haben
    const again = blocked();
    if (again) { log(t("macro.block." + again)); return; }
    m.confirmed = true;
    store(list);
  }
  await runMacro(m, log, update);
}

// ---------------- Bearbeiten ----------------

/** Eine Zeile im Fenster, wie sie dasteht (Name und G-Code noch ungeprüft) */
interface RawRow { id: string; name: string; gcode: string }

/** Zeilen aus dem Fenster → Makros (gleich für beide Fenster) */
function collectRows(raw: RawRow[], before: Macro[]): Macro[] {
  return raw.map(r => {
    const gcode = r.gcode.replace(/\r\n/g, "\n");
    const old = before.find(x => x.id === r.id);
    // anderer Inhalt = beim nächsten Mal wieder zeigen und fragen
    return { id: r.id, name: r.name.trim(), gcode, confirmed: !!old && old.confirmed && old.gcode === gcode };
  });
}
/** Fehlertext fürs Speichern, sonst "" */
function saveError(list: Macro[]): string {
  for (const m of list) {
    if (!m.name) return t("macro.err.noName");
    const { problem, line } = macroProblem(m.gcode);
    if (problem) return t("macro.err." + problem, { line, name: m.name });
  }
  return "";
}
/** Sichern: Fehlertext oder "" */
async function exportRows(list: Macro[]): Promise<string> {
  try {
    const path = await save({ defaultPath: "cnc-craft-macros.json", filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!path) return "";
    await writeFile(path, new TextEncoder().encode(buildMacroFile(list)));
    log(t("macro.exported", { n: list.length }));
    return "";
  } catch (e) { return String(e); }
}
/** Einlesen: neue Zeilen (höchstens bis MACRO_MAX) oder Fehlertext */
async function importRows(count: number): Promise<{ add: Macro[]; error: string }> {
  try {
    const path = await open({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
    if (!path || typeof path !== "string") return { add: [], error: "" };
    const add = parseMacroFile(await readTextFile(path), newId);
    const room = MACRO_MAX - count;
    const take = add.slice(0, Math.max(0, room));
    log(t("macro.imported", { n: Math.min(add.length, Math.max(0, room)) }));
    return { add: take, error: "" };
  } catch (e) { return { add: [], error: (e as Error).message === "invalid" ? t("macro.err.file") : String(e) }; }
}

function openEditor() {
  void loadRustUi().then(ui => {
    document.getElementById("macro-dialog-overlay")?.remove();
    const before = load();
    let push: ((json: string) => void) | null = null;
    const close = () => { push = null; ui!.close_macro_editor(); document.removeEventListener("keydown", onKey, true); };
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); } };
    const texts = Object.fromEntries([...keysWithPrefix("macro."), "dlg.cancel"].map(k => [k, t(k)]));
    ui!.open_macro_editor(JSON.stringify(texts), JSON.stringify({ rows: before.map(m => ({ id: m.id, name: m.name, gcode: m.gcode })), max: MACRO_MAX, nameMax: MACRO_NAME_MAX }), {
      bind: (cb: (json: string) => void) => { push = cb; },
      newId,
      save: (json: string) => {
        const list = collectRows(JSON.parse(json), before), err = saveError(list);
        if (err) return err;
        store(list); close(); render();
        return "";
      },
      export: (json: string) => { void exportRows(collectRows(JSON.parse(json), before)).then(error => { if (error) push?.(JSON.stringify({ error })); }); },
      import: (count: number) => {
        void importRows(count).then(r => push?.(JSON.stringify({ add: r.add.map(m => ({ id: m.id, name: m.name, gcode: m.gcode })), error: r.error || null })));
      },
      close,
    });
    document.addEventListener("keydown", onKey, true);
  });
}

export function initMacroPanel(logFn: (s: string) => void) {
  log = logFn;
  document.getElementById("macro-edit")?.addEventListener("click", openEditor);
  window.addEventListener(MACHINE_EVENT, update);
  render();
}
