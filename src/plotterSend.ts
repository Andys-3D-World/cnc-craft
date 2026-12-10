/**
 * PLOTTER SENDING – the HPGL file straight to a cutting plotter on a USB/serial port (src-tauri/src/plotsend.rs).
 *
 * Starts only with the button and a yes in the question before. Stop (the plotter section and the Stop button in the
 * job bar) ends the sending after the current small piece; then Rust sends only `PU;` (knife up). What the plotter
 * already has in its own memory it still cuts – that needs the pause key on the plotter. This is not an emergency stop.
 * Only in the app. NOT tried on a real plotter yet.
 * Starting, Rust's progress events, error texts and the USB list run in Rust (src-ui/pltsend.rs); stopping stays here.
 */
import { t } from "./i18n/i18n";
import { rustOnly } from "./wasm/rustNow";
import { loadRustUi, rustUiNow } from "./rustUi";

const KEY = "cnc_craft_plotter_send";
export const PLOTTER_SEND_EVENT = "cnc-plotter-send";

export interface SendState {
  sending: boolean;
  sent: number;
  total: number;
  waiting: boolean;
  port: string;
}

export const sendState: SendState = { sending: false, sent: 0, total: 0, waiting: false, port: "" };

export interface SendSettings { port: string; baud: number; flow: "software" | "hardware" | "none" }
/** port, baud and flow control: checked in src-wasm/plotset.rs */
const cleanSend = (raw: unknown): SendSettings => rustOnly("plotter_set", { op: "send", raw }, "plotter send");
/** filled by initPlotterSend() at start */
export let sendSettings: SendSettings = { port: "", baud: 9600, flow: "software" };

export function setSendSettings(p: Partial<SendSettings>) {
  sendSettings = cleanSend({ ...sendSettings, ...p });
  try { localStorage.setItem(KEY, JSON.stringify(sendSettings)); } catch { /* not saved */ }
}

const inApp = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

let log: (s: string) => void = () => {};
let inited = false;

function changed() {
  window.dispatchEvent(new Event(PLOTTER_SEND_EVENT));
}

// Starten, Fortschritt/Ende aus Rusts Ereignissen, Fehlertexte und USB-Liste: src-ui/pltsend.rs
const host = {
  t: (k: string, v?: Record<string, string | number>) => t(k, v), log: (s: string) => log(s), inApp, sendState, changed,
  settings: () => sendSettings,
  core: () => import("@tauri-apps/api/core"), event: () => import("@tauri-apps/api/event"),
};
function ui(): any | null {
  const u = rustUiNow();
  if (u && !inited) { inited = true; void u.plt_send_init(host).catch(() => { /* kein Horchen außerhalb der App */ }); }
  return u;
}
async function uiWait(): Promise<any | null> {
  return ui() ?? (await loadRustUi(), ui());
}

/** At start: where messages go, and listen to Rust's events */
export function initPlotterSend(logFn: (s: string) => void) {
  log = logFn;
  try { sendSettings = cleanSend(JSON.parse(localStorage.getItem(KEY) || "null")); } catch { sendSettings = cleanSend(null); }
  void loadRustUi().then(() => ui());
}

/** A plotter that shows up as a USB printer (no serial port), e.g. the VEVOR cutter */
export interface UsbPlotter { id: string; vid: number; pid: number; product: string }

export const isUsbPort = (port: string) => port.startsWith("usb:");

/** USB printers Rust finds (empty outside the app) */
export async function listUsbPlotters(): Promise<UsbPlotter[]> {
  const u = await uiWait();
  return u ? await u.plt_usb_list() : [];
}

/** Start sending (the caller has asked the user before). Returns an error text or null. Without the Rust UI: nothing is sent. */
export async function startSend(text: string): Promise<string | null> {
  const u = await uiWait();
  return u ? await u.plt_start(text) : t("plt.onlyApp");
}

/** Stop sending – does nothing harmful when nothing is being sent. Called by the Stop button of the job bar too. */
export function stopSend() {
  if (!inApp()) return;
  void import("@tauri-apps/api/core").then(({ invoke }) => invoke<boolean>("plotter_send_stop")).then(busy => {
    if (busy) log(t("plt.send.stopping"));
  }).catch(() => { /* nothing to stop */ });
}
