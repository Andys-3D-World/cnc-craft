/**
 * FREQUENZUMRICHTER (VFD) per Modbus (Reiter "Maschine", nur Fräse)
 *
 * Eigene Verbindung neben der Maschine: RS-485 über einen USB-Adapter (Modbus RTU) oder
 * Netzwerk (Modbus TCP). Drehzahl setzen, vorwärts/rückwärts/stopp, Ist-Drehzahl und
 * Störungscode lesen (jede Sekunde, solange verbunden).
 * Die Register stehen in Profilen (vfd.rs); „Eigenes Profil“ lässt alle Register selbst eintragen.
 * Gespeichert unter cnc_craft_vfd (wird über settingsStore.ts mitgesichert).
 */
import { invoke } from "@tauri-apps/api/core";
import { t, T } from "../i18n/i18n";
import { listPorts } from "../machine";
import { VFD_UNITS, vfdEsc as esc, vfdErr, vfdField, vfdPanelHtmlWith, vfdReg, vfdSetRpm, vfdStatusView } from "./vfdUi";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_vfd";
const CUSTOM = "custom";

type SpeedUnit = "hz100" | "hz10" | "rpm" | "percent100";
type ReadFn = "holding" | "input";
interface ReadReg { reg: number; read: ReadFn }
export interface VfdProfile {
  id: string; name: string;
  controlReg: number; cmdFwd: number; cmdRev: number; cmdStop: number;
  speedReg: number; speedUnit: SpeedUnit;
  actual: ReadReg | null; actualUnit: SpeedUnit;
  fault: ReadReg | null;
}
interface VfdStatus { rpm: number | null; hz: number | null; fault: number | null }

interface Settings {
  link: "rtu" | "tcp"; port: string; baud: number; parity: "N" | "E" | "O"; host: string;
  unit: number; profile: string; maxRpm: number; maxHz: number; rpm: number;
  custom: VfdProfile;
}

const UNITS: readonly SpeedUnit[] = VFD_UNITS;

function defaults(): Settings {
  return {
    link: "rtu", port: "", baud: 9600, parity: "N", host: "", unit: 1, profile: "delta", maxRpm: 24000, maxHz: 400, rpm: 12000,
    custom: {
      id: CUSTOM, name: "", controlReg: 0x2000, cmdFwd: 0x12, cmdRev: 0x22, cmdStop: 0x01, speedReg: 0x2001, speedUnit: "hz100",
      actual: { reg: 0x2103, read: "holding" }, actualUnit: "hz100", fault: { reg: 0x2100, read: "holding" },
    },
  };
}

let s: Settings = defaults();
let profiles: VfdProfile[] = [];
let connected = false;
let poll: number | undefined;
let polling = false;
let failCount = 0;
let log: (s: string) => void = () => {};

const hex = (n: number) => "0x" + n.toString(16).toUpperCase().padStart(4, "0");
/** "0x2000", "2000h" oder dezimal -> Zahl 0 … 65535 (null = leer/ungültig) – Rust (vfdUi.ts) */
const num = vfdReg;

function load() {
  try {
    const o = JSON.parse(localStorage.getItem(KEY) || "{}");
    if (o && typeof o === "object") s = { ...defaults(), ...o, custom: { ...defaults().custom, ...(o.custom || {}), id: CUSTOM } };
  } catch { /* kaputt -> Standard */ }
}
function save() { try { localStorage.setItem(KEY, JSON.stringify(s)); } catch { /* egal */ } }

function profile(): VfdProfile | undefined {
  return s.profile === CUSTOM ? s.custom : profiles.find(p => p.id === s.profile);
}

/** Fehler aus Rust (modbus.rs / vfd.rs) -> verständlicher Text (welcher Text: vfdUi.ts) */
function errText(e: unknown): string {
  const r = vfdErr(String(e));
  return "raw" in r ? r.raw : t(r.k, r.p);
}

/** Abschnitt im Reiter „Maschine“ – gebaut in Rust (vfdUi.ts), sonst die bisherige Fassung */
export function vfdPanelHtml(): string {
  return vfdPanelHtmlWith(t);
}

const $ = <E extends HTMLElement>(id: string) => document.getElementById(id) as E | null;

/** Formular aus den Einstellungen füllen */
function fill() {
  const setVal = (id: string, v: string | number) => { const el = $<HTMLInputElement>(id); if (el) el.value = String(v); };
  setVal("vfd-link", s.link);
  setVal("vfd-baud", s.baud);
  setVal("vfd-parity", s.parity);
  setVal("vfd-host", s.host);
  setVal("vfd-unit", s.unit);
  setVal("vfd-max-rpm", s.maxRpm);
  setVal("vfd-max-hz", s.maxHz);
  setVal("vfd-rpm", s.rpm);
  const sel = $<HTMLSelectElement>("vfd-profile");
  if (sel) {
    sel.innerHTML = profiles.map(p => `<option value="${esc(p.id)}">${esc(p.name)}</option>`).join("")
      + `<option value="${CUSTOM}">${esc(t("vfd.custom"))}</option>`;
    if (![...sel.options].some(o => o.value === s.profile)) s.profile = profiles[0]?.id || CUSTOM;
    sel.value = s.profile;
  }
  fillMap();
  showLink();
}

/** Registerkarte anzeigen – bei eingebauten Profilen nur lesen, bei „Eigenes Profil“ bearbeitbar */
function fillMap() {
  const p = profile();
  const box = $("vfd-map");
  if (!p || !box) return;
  const edit = s.profile === CUSTOM;
  const vals: Record<string, string> = {
    controlReg: hex(p.controlReg), speedReg: hex(p.speedReg), cmdFwd: hex(p.cmdFwd), cmdRev: hex(p.cmdRev), cmdStop: hex(p.cmdStop),
    speedUnit: p.speedUnit, actualReg: p.actual ? hex(p.actual.reg) : "", actualRead: p.actual?.read || "holding",
    actualUnit: p.actualUnit, faultReg: p.fault ? hex(p.fault.reg) : "", faultRead: p.fault?.read || "holding",
  };
  box.querySelectorAll<HTMLInputElement | HTMLSelectElement>("[data-r]").forEach(el => {
    el.value = vals[el.dataset.r || ""] ?? "";
    el.disabled = !edit || connected;
  });
  const copy = $<HTMLButtonElement>("vfd-copy");
  if (copy) copy.style.display = edit ? "none" : "";
  if (edit) (box as HTMLDetailsElement).open = true;
}

/** Eingaben im eigenen Profil übernehmen. false = Pflichtfeld fehlt/ungültig */
function readMap(): boolean {
  const box = $("vfd-map");
  if (!box || s.profile !== CUSTOM) return true;
  const v = (k: string) => (box.querySelector<HTMLInputElement>(`[data-r="${k}"]`)?.value || "");
  const need = ["controlReg", "speedReg", "cmdFwd", "cmdRev", "cmdStop"].map(k => num(v(k)));
  const c = s.custom;
  const unit = (x: string): SpeedUnit => (UNITS as string[]).includes(x) ? x as SpeedUnit : "hz100";
  const rd = (x: string): ReadFn => x === "input" ? "input" : "holding";
  c.speedUnit = unit(v("speedUnit"));
  c.actualUnit = unit(v("actualUnit"));
  const a = num(v("actualReg")), f = num(v("faultReg"));
  c.actual = a === null ? null : { reg: a, read: rd(v("actualRead")) };
  c.fault = f === null ? null : { reg: f, read: rd(v("faultRead")) };
  if (need.some(n => n === null)) return false;
  [c.controlReg, c.speedReg, c.cmdFwd, c.cmdRev, c.cmdStop] = need as number[];
  c.name = t("vfd.custom");
  return true;
}

function showLink() {
  const rtu = s.link === "rtu";
  const r = $("vfd-rtu"), tcp = $("vfd-tcp");
  if (r) r.style.display = rtu ? "" : "none";
  if (tcp) tcp.style.display = rtu ? "none" : "";
}

async function scanPorts() {
  const sel = $<HTMLSelectElement>("vfd-port");
  if (!sel) return;
  const ports = await listPorts();
  // Namen kommen vom USB-Gerät selbst – nie ungeprüft als HTML einsetzen
  sel.innerHTML = ports.length
    ? ports.map(p => `<option value="${esc(p.name)}">${esc(p.name)}${p.chip ? " – " + esc(p.chip) : ""}</option>`).join("")
    : `<option value="">${esc(t("m.noPorts"))}</option>`;
  if (ports.some(p => p.name === s.port)) sel.value = s.port;
}

function setUi() {
  const btn = $<HTMLButtonElement>("vfd-connect");
  if (btn) {
    btn.innerHTML = connected ? `⏏ ${T("vfd.disconnect")}` : `🔌 ${T("vfd.connect")}`;
    btn.className = connected ? "btn-secondary btn-danger-outline" : "btn-primary";
  }
  const live = $("vfd-live");
  if (live) live.style.display = connected ? "" : "none";
  const section = $("vfd-section");
  section?.querySelectorAll<HTMLInputElement | HTMLSelectElement | HTMLButtonElement>(
    "#vfd-link, #vfd-port, #vfd-scan, #vfd-baud, #vfd-parity, #vfd-host, #vfd-unit, #vfd-profile, #vfd-max-rpm, #vfd-max-hz",
  ).forEach(el => { el.disabled = connected; });
  fillMap();
}

function showStatus(st: VfdStatus | null) {
  const state = $("vfd-state"), fault = $("vfd-fault");
  if (!state || !fault) return;
  // was angezeigt wird, entscheidet Rust (vfdUi.ts); ohne Antwort bleibt die Störungszeile stehen
  const v = vfdStatusView(st);
  state.textContent = t(v.state.k, v.state.p);
  state.className = "sp-state " + (v.on ? "sp-on" : "sp-off");
  if (v.fault === undefined) return;
  fault.textContent = v.fault === null ? "" : t(v.fault.k, v.fault.p);
  fault.style.color = v.danger ? "var(--danger, #e5484d)" : "";
}

function startPoll() {
  stopPoll();
  failCount = 0;
  poll = window.setInterval(async () => {
    if (polling || !connected) return;
    polling = true;
    try {
      showStatus(await invoke<VfdStatus>("vfd_status"));
      failCount = 0;
    } catch (e) {
      // einmal melden, nicht jede Sekunde
      if (++failCount === 3) log(t("vfd.log.lost", { e: errText(e) }));
      if (failCount >= 3) showStatus(null);
    } finally {
      polling = false;
    }
  }, 1000);
}
function stopPoll() { if (poll !== undefined) { window.clearInterval(poll); poll = undefined; } }

async function doConnect() {
  const target = s.link === "tcp" ? "tcp://" + s.host.trim().replace(/^tcp:\/\//, "") : s.port;
  if (s.link === "tcp" ? !s.host.trim() : !s.port) { log(t("vfd.log.noTarget")); return; }
  if (!readMap()) { log(t("vfd.err.custom")); return; }
  save();
  const p = profile();
  if (!p) { log(t("vfd.err.profile")); return; }
  log(t("vfd.log.connecting", { target }));
  try {
    const st = await invoke<VfdStatus>("vfd_connect", {
      target, baud: s.baud, parity: s.parity, unit: s.unit, profile: s.profile,
      custom: s.profile === CUSTOM ? s.custom : null, maxRpm: s.maxRpm, maxHz: s.maxHz,
    });
    connected = true;
    log(t("vfd.log.connected", { name: p.name }));
    showStatus(st);
    startPoll();
  } catch (e) {
    log(t("vfd.log.failed", { e: errText(e) }));
    log(t("vfd.log.help"));
  }
  setUi();
}

async function doDisconnect() {
  stopPoll();
  try { await invoke("vfd_disconnect"); } catch { /* war schon weg */ }
  connected = false;
  log(t("vfd.log.disconnected"));
  setUi();
}

async function command(cmd: string, args: Record<string, unknown>, okKey: string, params: Record<string, string | number> = {}) {
  try {
    await invoke(cmd, args);
    log(t(okKey, params));
  } catch (e) {
    log(t("vfd.log.cmdFailed", { e: errText(e) }));
  }
}

/** Schalter „Rust“: der ganze Abschnitt läuft in Rust (src-ui/vfdw.rs); die Befehle an den Umrichter gehen weiter über
 *  invoke von hier (dieselben Tauri-Befehle). Ohne Rust: initVfdPanelTs. */
export function initVfdPanel(appendToConsole: (s: string) => void) {
  if (!options.rust2d) { initVfdPanelTs(appendToConsole); return; }
  void loadRustUi().then(ui => ui?.vfd_init ? ui.vfd_init({
    t, T, log: appendToConsole, esc, errText, listPorts,
    invoke: (cmd: string, args?: Record<string, unknown>) => invoke(cmd, args),
    reg: vfdReg, field: vfdField, setRpm: vfdSetRpm, statusView: vfdStatusView,
  }) : initVfdPanelTs(appendToConsole));
}

export function initVfdPanelTs(appendToConsole: (s: string) => void) {
  log = appendToConsole;
  load();
  const section = $("vfd-section");
  if (!section) return;

  void (async () => {
    try { profiles = await invoke<VfdProfile[]>("vfd_profiles"); } catch { profiles = []; }
    fill();
    setUi();
    await scanPorts();
  })();

  section.addEventListener("change", (e) => {
    const el = e.target as HTMLInputElement | HTMLSelectElement;
    switch (el.id) {
      case "vfd-link": s.link = el.value === "tcp" ? "tcp" : "rtu"; showLink(); break;
      case "vfd-port": s.port = el.value; break;
      case "vfd-baud": s.baud = vfdField(el.id, el.value, s.maxRpm); break;
      case "vfd-parity": s.parity = el.value === "E" ? "E" : el.value === "O" ? "O" : "N"; break;
      case "vfd-host": s.host = el.value.trim(); break;
      case "vfd-unit": s.unit = vfdField(el.id, el.value, s.maxRpm); el.value = String(s.unit); break;
      case "vfd-profile": s.profile = el.value; fillMap(); break;
      case "vfd-max-rpm": s.maxRpm = vfdField(el.id, el.value, s.maxRpm); el.value = String(s.maxRpm); break;
      case "vfd-max-hz": s.maxHz = vfdField(el.id, el.value, s.maxRpm); el.value = String(s.maxHz); break;
      case "vfd-rpm": s.rpm = vfdField(el.id, el.value, s.maxRpm); el.value = String(s.rpm); break;
      default: if (el.dataset.r) readMap();
    }
    save();
  });

  $("vfd-scan")?.addEventListener("click", () => void scanPorts());
  $("vfd-port")?.addEventListener("focus", () => { if (!connected) void scanPorts(); });
  $("vfd-copy")?.addEventListener("click", () => {
    const p = profile();
    if (!p) return;
    s.custom = { ...JSON.parse(JSON.stringify(p)), id: CUSTOM, name: t("vfd.custom") };
    s.profile = CUSTOM;
    save();
    fill();
  });
  $("vfd-connect")?.addEventListener("click", async (e) => {
    const btn = e.currentTarget as HTMLButtonElement;
    btn.disabled = true;
    try { await (connected ? doDisconnect() : doConnect()); } finally { btn.disabled = false; }
  });
  $("vfd-set")?.addEventListener("click", () => {
    const rpm = vfdSetRpm($<HTMLInputElement>("vfd-rpm")?.value ?? "", s.maxRpm);
    s.rpm = rpm;
    save();
    void command("vfd_set_speed", { rpm }, "vfd.log.speed", { rpm });
  });
  const dir = (direction: string, key: string) => () => void command("vfd_set_direction", { direction }, key);
  $("vfd-fwd")?.addEventListener("click", dir("fwd", "vfd.log.fwd"));
  $("vfd-rev")?.addEventListener("click", dir("rev", "vfd.log.rev"));
  $("vfd-stop")?.addEventListener("click", dir("stop", "vfd.log.stop"));
}
