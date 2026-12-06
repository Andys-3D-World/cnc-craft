/**
 * $$-EINSTELLUNGEN – verständlich erklärt (Reiter "Einstellungen ($$)")
 *
 *  - alle GRBL-1.1-Einstellungen mit Name, Einheit und Erklärung in Klartext
 *  - Achsen als Tabelle (Schritte/mm, max. Geschwindigkeit, Beschleunigung, Verfahrweg)
 *  - Ja/Nein als Haken, Achsen-Masken ($3, $23 …) als X/Y/Z-Haken
 *  - geänderte Werte werden markiert und erst mit "Schreiben" an die Maschine geschickt
 *  - Sichern in eine Datei / Wiederherstellen aus einer Datei
 *  - Werkseinstellung: $RST=$ (Einstellungen), $RST=# (Nullpunkte), $RST=* (alles) – vorher automatisch sichern
 *  - Schritte/mm-Rechner: Soll-Strecke fahren, nachmessen, neuen Wert übernehmen
 *  - unbekannte Einstellungen (grblHAL, FluidNC …) werden trotzdem angezeigt und sind änderbar
 */
import { save, open } from "@tauri-apps/plugin-dialog";
import { writeFile, readTextFile } from "@tauri-apps/plugin-fs";
import { t } from "../i18n/i18n";
import { machine, MACHINE_EVENT, sendAndWait, send, errorText, canCommand, fmtBuildDate, activeMachineId } from "../machine";
import { hal, resetHal, flushHal, swapHal, startHalRecord, takeHalRecord, HalSetting } from "../grblhalInfo";
import { halInfoNow } from "../halinfoRust";
import { keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";

type Kind = "int" | "float" | "bool" | "mask" | "enum" | "text" | "bits" | "radio" | "password";
interface Def { n: number; kind: Kind; unit?: string; group: string; opts?: number[] }

const DEFS: Def[] = [
  { n: 0, kind: "int", unit: "µs", group: "motor" },
  { n: 1, kind: "int", unit: "ms", group: "motor" },
  { n: 2, kind: "mask", group: "motor" },
  { n: 3, kind: "mask", group: "motor" },
  { n: 4, kind: "bool", group: "motor" },
  { n: 5, kind: "bool", group: "limits" },
  { n: 6, kind: "bool", group: "motor" },
  { n: 10, kind: "int", group: "general" },
  { n: 11, kind: "float", unit: "mm", group: "general" },
  { n: 12, kind: "float", unit: "mm", group: "general" },
  { n: 13, kind: "bool", group: "general" },
  { n: 20, kind: "bool", group: "limits" },
  { n: 21, kind: "bool", group: "limits" },
  { n: 22, kind: "bool", group: "limits" },
  { n: 23, kind: "mask", group: "limits" },
  { n: 24, kind: "float", unit: "mm/min", group: "limits" },
  { n: 25, kind: "float", unit: "mm/min", group: "limits" },
  { n: 26, kind: "int", unit: "ms", group: "limits" },
  { n: 27, kind: "float", unit: "mm", group: "limits" },
  { n: 30, kind: "float", unit: "S", group: "spindle" },
  { n: 31, kind: "float", unit: "S", group: "spindle" },
  { n: 32, kind: "bool", group: "spindle" },
  // ---- MKS-Boards (DLC32, DLC32 MAX) – nur sichtbar, wenn das Board sie meldet ----
  { n: 40, kind: "bool", group: "mks" },
  { n: 41, kind: "bool", group: "mks" },
  { n: 42, kind: "enum", group: "mks", opts: [0, 1, 2] },
  { n: 43, kind: "enum", group: "mks", opts: [0, 1, 2] },
  { n: 44, kind: "enum", group: "mks", opts: [0, 1, 2] },
  { n: 45, kind: "enum", group: "mks", opts: [0, 1, 2] },
  { n: 46, kind: "enum", group: "mks", opts: [1, 2] },
  { n: 47, kind: "bool", group: "mks" },
  { n: 48, kind: "enum", group: "mks", opts: [0, 1, 2] },
  { n: 50, kind: "enum", group: "mks", opts: [0, 1, 2, 3] },
  { n: 51, kind: "text", group: "mks" },
  { n: 52, kind: "text", group: "mks" },
  { n: 53, kind: "text", group: "mks" },
  { n: 54, kind: "text", group: "mks" },
  { n: 453, kind: "float", unit: "mm", group: "mks" },
  { n: 454, kind: "float", unit: "mm", group: "mks" },
  { n: 455, kind: "float", unit: "mm", group: "mks" },
  { n: 456, kind: "float", unit: "mm/min", group: "mks" },
  { n: 457, kind: "float", unit: "mm/min", group: "mks" }
];
const AXIS_BASE = [100, 110, 120, 130];          // Schritte/mm, Geschw., Beschl., Verfahrweg
const AXES = ["X", "Y", "Z", "A", "B", "C"];
const GROUPS = ["limits", "spindle", "motor", "general", "mks"];

/** GRBL-Optionen aus [OPT:…] (Buchstaben) */
const OPT_KEYS = "VNMCPZHTADS0R+*$#IEWL2";

const edits = new Map<string, string>();   // geänderte Werte (noch nicht geschrieben)
let log: (s: string) => void = () => {};
let busy = false;

function esc(s: string): string {
  return s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));
}

const known = new Set<string>([...DEFS.map(d => "$" + d.n), ...AXIS_BASE.flatMap(b => AXES.map((_, i) => "$" + (b + i)))]);
const mksKeys = new Set<string>(DEFS.filter(d => d.group === "mks").map(d => "$" + d.n));

// ---- grblHAL: Art, Name und Beschreibung kommen vom Board ($ES / $ESG, siehe grblhalInfo.ts) ----
const isHal = () => machine.firmware === "grblHAL";
/** Bei grblHAL bedeuten $40–$54 etwas anderes als bei der MKS-Firmware */
const isKnown = (k: string) => known.has(k) && !(isHal() && mksKeys.has(k));

function halKind(s: HalSetting): Kind {
  switch (s.type) {
    case 0: return "bool";
    case 1: case 2: return "bits";
    case 3: return "radio";
    case 4: return "mask";
    case 6: return "float";
    case 7: case 9: return "text";
    case 8: return "password";
    default: return "int";
  }
}
/** Eingabefeld-Art: bei grblHAL so, wie das Board es meldet (z. B. ist $4 dort eine Achsen-Maske) */
function kindFor(n: number, fallback: Kind): Kind {
  const s = isHal() ? hal.settings.get(n) : undefined;
  return s ? halKind(s) : fallback;
}
/** WLAN-Passwörter nie offen zeigen: MKS $52/$54, grblHAL $75/$77 und alles, was grblHAL als Passwort meldet */
function isSecret(key: string): boolean {
  if (!isHal()) return key === "$52" || key === "$54";
  return key === "$75" || key === "$77" || hal.settings.get(parseInt(key.slice(1), 10))?.type === 8;
}

/** grblHAL-Beschreibungen schon versucht zu laden (je Maschine, damit es nicht in Schleife fragt) */
const halTried = new Set<string>();

/** Eigene Übersetzung vorhanden? Sonst null */
function own(key: string, p?: Record<string, string | number>): string | null {
  const v = t(key, p);
  return v === key ? null : v;
}

function cur(key: string): string {
  return edits.has(key) ? edits.get(key)! : (machine.settings.get(key) ?? "");
}

function axisCount(): number {
  let n = 3;
  for (let i = 3; i < AXES.length; i++) if (machine.settings.has("$" + (100 + i))) n = i + 1;
  return n;
}

// ---------------------------------------------------------------------
// Darstellung
// ---------------------------------------------------------------------

function render() {
  const root = document.getElementById("settings-page");
  if (!root) return;
  renderRust(root);
}

/**
 * Kann grblHAL jetzt nach den Beschreibungen gefragt werden? Nicht während einer Referenzfahrt oder Bewegung: dann
 * liest das Board keine Befehle, die Fragen laufen ins Leere (Referenzfahrt beim Verbinden direkt nach $$ – gefunden
 * von Andreas). Gefragt wird dann, sobald die Maschine wieder still steht.
 */
function halReady(): boolean {
  const s = machine.status.state;
  return (!s || s === "Idle" || s === "Alarm") && machine.homeState !== "pending";
}

/** grblHAL ohne Beschreibungen (z. B. nach dem Umschalten von einer anderen Maschine oder nach der Referenzfahrt): einmal selbst nachladen */
function autoLoadHal() {
  if (isHal() && machine.connected && machine.settings.size > 0 && !hal.loaded && !busy && !machine.job.active && halReady() && !halTried.has(activeMachineId())) {
    halTried.add(activeMachineId());
    setTimeout(async () => {
      if (busy || !machine.connected) return;
      if (!halReady()) { halTried.delete(activeMachineId()); return; } // inzwischen losgefahren: beim nächsten Stillstand
      busy = true; render();
      try { await loadHalDetails(); } finally { busy = false; render(); }
    }, 50);
  }
}

/** grblHAL nach seinen Einstellungen fragen (Gruppen, Arten, Beschreibungen) */
async function loadHalDetails() {
  resetHal();
  startHalRecord();
  for (const cmd of ["$EG", "$ES", "$ESG"]) {
    const r = await sendAndWait(cmd, 10000, true);
    if (!r.ok && cmd === "$ES" && hal.settings.size === 0) break; // ältere grblHAL-Version ohne $ES
  }
  flushHal();
  halInfoNow(takeHalRecord()); // Rust liest dieselben Zeilen; seine Einstellungen gelten, wenn sie vollständig sind
  hal.loaded = hal.settings.size > 0;
  // unterwegs losgefahren (z. B. Referenzfahrt beim Verbinden): keine Fehlermeldung, beim nächsten Stillstand neu fragen
  if (!hal.loaded && !halReady()) { halTried.delete(activeMachineId()); return; }
  log(hal.loaded ? t("sp.hal.loaded", { n: hal.settings.size }) : t("sp.hal.failed"));
}

// ---------------------------------------------------------------------
// Gezeichnet wird in Rust (src-ui/settingsw.rs). Lesen, Schreiben, Sichern, Rechner-Fahrt und
// Werkseinstellung bleiben hier – Rust bekommt den Stand als Daten und meldet Felder und Klicks zurück.
// Texte vom Board (Namen, Beschreibungen, Werte) kommen nur als Text in die Oberfläche.
// ---------------------------------------------------------------------

/** Eingabefeld als Daten */
function fieldModel(key: string, kind: Kind, def?: Def, labels: string[] = []) {
  const v = cur(key);
  const changed = edits.has(key);
  if (!machine.settings.has(key) && !edits.has(key)) return { t: "na" };
  if (kind === "bits") {
    const m = parseInt(v, 10) || 0;
    const names = labels.length ? labels : ["0", "1", "2", "3", "4", "5", "6", "7"];
    return { t: "bits", key, v, changed, boxes: names.map((l, i) => ({ i, label: l, on: !!(m & (1 << i)) })).filter(b => b.label !== "N/A") };
  }
  if (kind === "radio") {
    const n = parseInt(v, 10);
    const names = labels.length ? labels : [v];
    return { t: "select", key, changed, opts: names.map((l, i) => ({ v: String(i), label: `${i} – ${l}`, sel: i === n })).filter((_, i) => names[i] !== "N/A"),
      extra: n >= 0 && n < names.length ? null : v };
  }
  if (kind === "password") return { t: "text", key, v, changed, secret: true };
  if (kind === "bool") return { t: "bool", key, changed, on: v.trim() === "1", label: t(v.trim() === "1" ? "set.on" : "set.off") };
  if (kind === "mask") {
    const m = parseInt(v, 10) || 0;
    return { t: "mask", key, v, changed, boxes: AXES.slice(0, Math.max(3, axisCount())).map((a, i) => ({ i, label: a, on: !!(m & (1 << i)) })) };
  }
  if (kind === "enum" && def?.opts) {
    const n = parseInt(v, 10);
    return { t: "select", key, changed, opts: def.opts.map(o => ({ v: String(o), label: `${o} – ${t(`set.${def.n}.o${o}`)}`, sel: o === n })),
      extra: def.opts.includes(n) ? null : v };
  }
  if (kind === "text") return { t: "text", key, v, changed, secret: isSecret(key) };
  return { t: "num", key, v, changed, kind };
}

/** Der ganze Reiter als Daten */
function rustModel() {
  const connected = machine.connected;
  if (connected && machine.protocol === "k40") return { mode: "k40", text: t("sp.k40.text", { board: esc(machine.version || "M2") }) };
  if (connected && machine.protocol === "marlin") return { mode: "marlin", text: t("sp.marlin.text", { v: esc(machine.version || "?") }) };
  if (connected && machine.protocol === "ruida") return { mode: "ruida", text: t("sp.ruida.text", { card: esc(machine.version || "?") }) };
  const haveData = machine.settings.size > 0;
  const axes = axisCount();
  const bi = machine.info;
  const board = !connected || (!bi.version && !bi.name && !bi.raw.length) ? null : {
    rows: [
      [t("sp.board.name"), bi.name], [t("sp.board.version"), bi.version], [t("sp.board.date"), bi.date ? fmtBuildDate(bi.date) : ""],
      [t("sp.board.firmware"), `${machine.firmware} ${machine.version}`.trim()], [t("sp.board.buffer"), bi.rx ? `${bi.rx} ${t("sp.board.chars")}` : ""],
      [t("sp.board.esp"), bi.fw],
    ].filter(([, v]) => v).map(([label, value]) => ({ label, value })),
    opts: [...(bi.options || "")].filter(c => OPT_KEYS.includes(c)).map(c => {
      const k = `sp.opt.${c === "$" ? "dollar" : c === "#" ? "hash" : c === "*" ? "star" : c === "+" ? "plus" : c}`;
      return t(k) === k ? c : t(k);
    }).join(" · ") || null,
    raw: bi.raw,
  };
  const row = (key: string, name: string, desc: string | null, en: string | null, f: object, unit: string | null, range: string | null = null, reboot: string | null = null) =>
    ({ key, changed: edits.has(key), name, desc, en, range, reboot, f, unit });
  const sections: object[] = [];
  if (haveData) {
    for (const g of GROUPS) {
      if (g === "mks" && (isHal() || !DEFS.some(d => d.group === "mks" && machine.settings.has("$" + d.n)))) continue;
      sections.push({ titleKey: "sp.group." + g, title: null, count: null, rows: DEFS.filter(d => d.group === g).map(d => {
        const key = "$" + d.n;
        return row(key, t(`set.${d.n}.n`), t(`set.${d.n}.d`), null, fieldModel(key, kindFor(d.n, d.kind), d, hal.settings.get(d.n)?.labels), d.unit ?? null);
      }), other: null });
    }
    const others = [...machine.settings.keys()].filter(k => !isKnown(k)).sort((a, b) => parseInt(a.slice(1), 10) - parseInt(b.slice(1), 10));
    if (isHal() && hal.loaded) {
      const byGroup = new Map<number, string[]>();
      for (const k of others) {
        const g = hal.settings.get(parseInt(k.slice(1), 10))?.group ?? -1;
        if (!byGroup.has(g)) byGroup.set(g, []);
        byGroup.get(g)!.push(k);
      }
      for (const g of [...byGroup.keys()].sort((a, b) => a - b)) {
        const own_ = g >= 0 && hal.groups.get(g);
        sections.push({ titleKey: own_ ? null : "sp.group.other", title: own_ || null, count: byGroup.get(g)!.length, other: null, rows: byGroup.get(g)!.map(key => {
          const n = parseInt(key.slice(1), 10);
          const s = hal.settings.get(n);
          // Referenzfahrt-Schritte $44–$49 teilen sich Texte; Name im Netz $310/$320 wie $300
          const cycle = n >= 44 && n <= 49 ? { n: n - 43 } : undefined;
          const tn = n === 310 || n === 320 ? 300 : n;
          const name = own(cycle ? "hal.homeCycle.n" : `hal.${tn}.n`, cycle) ?? esc(s?.name || key);
          const ownDesc = own(cycle ? "hal.homeCycle.d" : `hal.${tn}.d`);
          const kind: Kind = s ? halKind(s) : (Number.isFinite(parseFloat(machine.settings.get(key) || "")) ? "float" : "text");
          return row(key, name, ownDesc || null, ownDesc == null && s?.desc ? s.desc : null, fieldModel(key, kind, undefined, s?.labels), s?.unit || null,
            s && (s.min || s.max) ? t("sp.hal.range", { min: s.min || "–", max: s.max || "–" }) : null, s?.reboot ? `↻ ${t("sp.hal.reboot")}` : null);
        }) });
      }
    } else if (others.length) {
      sections.push({ titleKey: "sp.group.other", title: null, count: others.length, rows: [], other: {
        desc: t("sp.otherDesc", { fw: esc(machine.firmware || "?") }),
        items: others.map(k => ({ key: k, changed: edits.has(k),
          f: fieldModel(k, isSecret(k) ? "password" : Number.isFinite(parseFloat(machine.settings.get(k) || "")) ? "float" : "text") })),
      } });
    }
  }
  return {
    mode: "grbl", connected, busy, haveData, edits: edits.size,
    write: t("sp.write", { n: edits.size }),
    status: connected
      ? (haveData ? t("sp.statusData", { fw: esc(`${machine.firmware} ${machine.version}`.trim() || "GRBL"), n: machine.settings.size }) : t("sp.statusNoData"))
      : t("sp.statusOffline"),
    board, fluid: machine.firmware === "FluidNC",
    halNote: isHal() && haveData ? t(hal.loaded ? "sp.hal.note" : "sp.hal.notLoaded") : null,
    empty: haveData ? null : t(connected ? "sp.emptyConnected" : "sp.emptyOffline"),
    axes: haveData ? AXES.slice(0, axes).map((a, ai) => ({ a, cells: AXIS_BASE.map(b => ({ key: "$" + (b + ai), f: fieldModel("$" + (b + ai), "float") })) })) : [],
    calcAxes: ["X", "Y", "Z"].slice(0, Math.max(3, axes)),
    steps: Object.fromEntries(AXES.map((a, i) => [a, cur("$" + (100 + i))])),
    sections,
  };
}

function renderRust(root: HTMLElement) {
  // grblHAL-Beschreibungen einmal nachladen (nicht bei K40/Marlin/Ruida)
  if (!(machine.connected && ["k40", "marlin", "ruida"].includes(machine.protocol))) autoLoadHal();
  const data = JSON.stringify(rustModel());
  void loadRustUi().then(ui => {
    const texts = JSON.stringify(Object.fromEntries(["sp.", "set.on", "set.off"].flatMap(p => keysWithPrefix(p)).map(k => [k, t(k)])));
    ui!.mount_settings_page(root, texts, data, {
      change: (el: HTMLInputElement | HTMLSelectElement) => fieldChange(el),
      read: () => readAll(), write: () => writeAll(), discard: () => { edits.clear(); render(); },
      backup: () => backup(), restore: () => restore(), factory: () => openFactoryReset(),
      m503: () => { send("M503").catch(e => log(`${t("log.error")} ${e}`)); },
      calcApply: (key: string, v: number) => calcApply(key, v),
      calcMove: (axis: string, target: string) => calcMove(axis, target),
    });
  });
}

// ---------------------------------------------------------------------
// Bedienung
// ---------------------------------------------------------------------

function setEdit(key: string, value: string) {
  const orig = machine.settings.get(key);
  if (orig !== undefined && normalize(orig) === normalize(value)) edits.delete(key);
  else edits.set(key, value);
}
function normalize(v: string) {
  const n = parseFloat(v);
  return Number.isFinite(n) ? String(n) : v.trim();
}

/** Feld geändert (Rust-Reiter: data-key/-kind/-bit am Feld) */
function fieldChange(inp: HTMLInputElement | HTMLSelectElement) {
  const key = inp.dataset.key!;
  const kind = inp.dataset.kind as Kind;
  const checked = (inp as HTMLInputElement).checked;
  if (kind === "bool") setEdit(key, checked ? "1" : "0");
  else if (kind === "enum") setEdit(key, inp.value);
  else if (kind === "text") {
    const v = inp.value.trim();
    if (!v) { inp.value = cur(key); return; }
    setEdit(key, v);
  }
  else if (kind === "mask") {
    let m = parseInt(cur(key), 10) || 0;
    const bit = 1 << parseInt(inp.dataset.bit!, 10);
    m = checked ? (m | bit) : (m & ~bit);
    setEdit(key, String(m));
  } else {
    const v = inp.value.trim().replace(",", ".");
    if (v === "" || !Number.isFinite(parseFloat(v))) { inp.value = cur(key); return; }
    setEdit(key, v);
  }
  render();
}

/** Rechner: neuen Schritte/mm-Wert als Änderung übernehmen */
function calcApply(key: string, newVal: number) {
  setEdit(key, String(newVal));
  render();
  log(t("sp.calc.applied", { key, v: newVal }));
}

/** Rechner: Soll-Strecke fahren (nach Rückfrage, nur wenn die Maschine Befehle annimmt) */
async function calcMove(axis: string, target: string) {
  if (!canCommand()) { log(t("conn.connectFirst")); return; }
  const d = parseFloat(target);
  if (!(d > 0)) return;
  if (!window.confirm(t("sp.calc.confirmMove", { a: axis, d }))) return;
  try { await send(`$J=G21 G91 ${axis}${d} F500`); } catch (e) { log(`${t("log.error")} ${e}`); }
}

async function readAll() {
  if (!machine.connected) return;
  busy = true; render();
  const res = await sendAndWait("$$", 8000);
  if (res.ok || machine.settings.size > 0) log(t("sp.readOk", { n: machine.settings.size }));
  else log(t("sp.readFailed"));
  // grblHAL: einmal je Verbindung die Beschreibungen holen
  if (isHal() && !hal.loaded && machine.settings.size > 0 && halReady()) await loadHalDetails();
  busy = false;
  render();
}

async function writeAll() {
  if (!edits.size || !machine.connected) return;
  if (!canCommand()) { log(t("m.why.job running")); return; }
  if (!window.confirm(t("sp.confirmWrite", { n: edits.size }))) return;
  busy = true; render();
  const keys = [...edits.keys()].sort((a, b) => parseInt(a.slice(1), 10) - parseInt(b.slice(1), 10));
  const unsure: Array<{ key: string; v: string }> = [];
  let ok = 0, failed = 0;
  for (const key of keys) {
    const v = edits.get(key)!;
    const r = await sendAndWait(`${key}=${v}`, 4000);
    if (r.ok) { ok++; edits.delete(key); }
    else if (r.code !== undefined && r.code > 0) { failed++; log(t("sp.writeFailed", { key, v, text: errorText(r.code) })); }
    else unsure.push({ key, v }); // keine Antwort – nach dem Zurücklesen prüfen
  }
  busy = false;
  // Zurücklesen: was wirklich auf der Maschine steht, zählt
  await readAll();
  for (const u of unsure) {
    const now = machine.settings.get(u.key);
    if (now !== undefined && normalize(now) === normalize(u.v)) { ok++; edits.delete(u.key); }
    else { failed++; log(t("sp.writeFailed", { key: u.key, v: u.v, text: t("sp.noAnswer") })); }
  }
  log(t("sp.written", { ok, failed }));
  render();
}

async function backup(): Promise<boolean> {
  try {
    const p = await save({ title: t("sp.backup"), defaultPath: `grbl-settings-${(machine.firmware || "grbl").toLowerCase()}.txt`, filters: [{ name: "Text", extensions: ["txt", "nc"] }] });
    if (!p) return false;
    const keys = [...machine.settings.keys()].sort((a, b) => parseInt(a.slice(1), 10) - parseInt(b.slice(1), 10));
    const text = `; CNC Craft – ${machine.firmware} ${machine.version} – ${new Date().toISOString()}\n` + keys.map(k => `${k}=${machine.settings.get(k)}`).join("\n") + "\n";
    await writeFile(String(p), new TextEncoder().encode(text));
    log(t("sp.backupSaved", { p: String(p) }));
    return true;
  } catch (e) { log(`${t("log.error")} ${e}`); return false; }
}

// ---------------------------------------------------------------------
// Werkseinstellung (GRBL 1.1, grblHAL, Grbl_ESP32 / MKS, FluidNC)
//   $RST=$  alle $-Einstellungen auf die Werte der Firmware
//   $RST=#  Nullpunkte G54–G59, G28/G30, G92 und Werkzeuglänge löschen
//   $RST=*  beides (bei ESP32-Boards zusätzlich die WLAN-Zugangsdaten)
// ---------------------------------------------------------------------

type RstKind = "$" | "#" | "*";

function isEsp32Board(): boolean {
  const s = `${machine.firmware} ${machine.version} ${machine.info.name || ""} ${machine.info.fw || ""}`;
  return /FluidNC|ESP32|MKS|DLC32/i.test(s) || machine.port.startsWith("tcp://");
}

function openFactoryReset() {
  if (!machine.connected) return;
  if (!canCommand() || machine.job.active) { log(t("m.why.job running")); return; }
  const esp = isEsp32Board();
  const viaWifi = machine.port.startsWith("tcp://");
  const haveData = machine.settings.size > 0;
  const fluid = machine.firmware === "FluidNC";
  // Fenster aus src-ui/settingsw.rs, Sichern und Zurücksetzen bleiben hier
  const texts = JSON.stringify(Object.fromEntries(keysWithPrefix("sp.rst.").map(k => [k, t(k)])));
  const data = JSON.stringify({ esp, viaWifi, haveData, fluid });
  void loadRustUi().then(ui => {
    ui!.open_sp_reset(texts, data, { go: (k: RstKind, wantBackup: boolean) => factoryGo(k, wantBackup, () => ui!.close_sp_reset()) });
  });
}

/** Werkseinstellung: nachfragen, sichern (wenn gewünscht), Fenster schließen, zurücksetzen */
async function factoryGo(k: RstKind, wantBackup: boolean, close: () => void) {
  if (!window.confirm(t("sp.rst.confirm", { what: t("sp.rst.o" + (k === "$" ? "1" : k === "#" ? "2" : "3")) }))) return;
  if (wantBackup && k !== "#") {
    // ohne gespeicherte Sicherung kein Zurücksetzen (Abbrechen im Speichern-Dialog = abbrechen)
    if (!(await backup())) { log(t("sp.rst.noBackup")); return; }
  }
  close();
  await factoryReset(k);
}

async function factoryReset(k: RstKind) {
  if (!machine.connected) return;
  busy = true; render();
  log(t("sp.rst.running", { cmd: `$RST=${k}` }));
  const r = await sendAndWait(`$RST=${k}`, 8000);
  busy = false;
  if (!r.ok && r.code !== undefined && r.code > 0) {
    log(t("sp.rst.failed", { text: errorText(r.code) }));
    render();
    return;
  }
  edits.clear();
  log(t(k === "#" ? "sp.rst.doneOffsets" : "sp.rst.done"));
  if (k !== "#") {
    machine.settings.clear();
    await new Promise(res => setTimeout(res, 600));
    if (machine.connected) await readAll();
  }
  render();
}

async function restore() {
  try {
    const p = await open({ multiple: false, directory: false, title: t("sp.restore"), filters: [{ name: "Text", extensions: ["txt", "nc", "gcode"] }] });
    if (!p) return;
    const path = typeof p === "object" && p !== null ? (p as any).path : p;
    const text = await readTextFile(String(path));
    let n = 0;
    for (const line of text.split(/\r?\n/)) {
      const m = line.trim().match(/^(\$\d+)\s*=\s*([-\d.]+)/);
      if (!m) continue;
      if (!machine.settings.has(m[1])) continue;
      setEdit(m[1], m[2]);
      n++;
    }
    log(t("sp.restoreLoaded", { n, changed: edits.size }));
    render();
  } catch (e) { log(`${t("log.error")} ${e}`); }
}

export function initSettingsPage(logFn: (s: string) => void) {
  log = logFn;
  let pending = 0;
  let autoReadAt = 0; // Board meldet sich evtl. zweimal (Status + Startmeldung) -> nur einmal lesen
  window.addEventListener(MACHINE_EVENT, (e: Event) => {
    const { type, data } = (e as CustomEvent).detail || {};
    if (type === "setting") {
      // viele Zeilen hintereinander -> nur einmal neu zeichnen
      clearTimeout(pending);
      pending = window.setTimeout(render, 120);
    } else if (type === "switched") {
      // andere Maschine ausgewählt: Änderungen und grblHAL-Infos gehörten zur alten
      edits.clear();
      swapHal(data?.from, data?.id || activeMachineId());
      render();
    } else if (type === "welcome") {
      resetHal();
      halTried.delete(activeMachineId()); // neue Verbindung: Beschreibungen neu holen
      // Beim Verbinden gleich lesen (kurz warten, bis $I durch ist)
      if (machine.protocol === "grbl" && Date.now() - autoReadAt > 5000) {
        autoReadAt = Date.now();
        setTimeout(() => { if (machine.connected && !machine.job.active && !busy) readAll(); }, 700);
      }
      render();
    } else if (type === "state") {
      // Referenzfahrt oder Bewegung vorbei: noch fehlende grblHAL-Beschreibungen jetzt holen
      autoLoadHal();
    } else if (type === "info") {
      clearTimeout(pending);
      pending = window.setTimeout(render, 150);
    } else if (type === "connected" || type === "disconnected") {
      if (type === "disconnected") { edits.clear(); resetHal(); }
      render();
    }
  });
  window.addEventListener("cnc-language-changed", render);
  render();
}
