/**
 * USB-SUCHE: Fenster für die Suche nach GRBL-Steuerungen an den USB-Ports.
 *
 * Startet erst nach dem Klick im Fenster (mit Hinweis): Das Öffnen eines Ports setzt viele Boards zurück.
 * Portnamen kommen vom Gerät → nur als Text einsetzen.
 */
import { listen } from "@tauri-apps/api/event";
import { t, keysWithPrefix } from "../i18n/i18n";
import { portScan, portScanCancel, PortHit } from "../machine";
import { options } from "../editor/editorState";
import { loadRustUi } from "../rustUi";

/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
type POut = {
  status(text: string): void;
  clear(): void;
  hit(text: string): void;
  running(on: boolean): void;
  remove(): void;
};

/** Suchen, Abbrechen, Verwenden – für beide Fenster gleich */
function portCtl(bauds: number[], log: (s: string) => void, use: (hit: PortHit) => void, out: POut) {
  let running = false;
  const hits: PortHit[] = [];
  const unlisten: (() => void)[] = [];
  const stopListening = () => { unlisten.splice(0).forEach(u => u()); };
  const close = () => {
    if (running) void portScanCancel().catch(() => {});
    stopListening();
    out.remove();
  };
  const addHit = (h: PortHit) => {
    hits.push(h);
    out.hit(`${h.port} · ${h.baud} Baud${h.firmware ? " · " + h.firmware : ""}`);
  };
  return {
    close,
    cancel: () => { if (running) void portScanCancel().catch(() => {}); else close(); },
    use: (i: number) => {
      const h = hits[i];
      if (running || !h) return;
      close();
      use(h);
    },
    start: async () => {
      running = true;
      out.running(true);
      hits.length = 0;
      out.clear();
      out.status(t("usb.searching"));
      let text = "";
      try {
        unlisten.push(await listen<{ port: string; index: number; total: number; skipped: boolean }>("port-scan", e => {
          const p = e.payload;
          out.status(t(p.skipped ? "usb.skip" : "usb.trying", { port: p.port, i: p.index + 1, n: p.total }));
        }));
        unlisten.push(await listen<PortHit>("port-scan-found", e => addHit(e.payload)));
        const found = await portScan(bauds);
        text = found.length ? t("usb.foundN", { n: found.length }) : t("usb.none");
      } catch (e) {
        const k = "usb.err." + String(e);
        text = t(k) !== k ? t(k) : t("usb.failed", { e: String(e) });
      }
      out.status(text);
      log(text);
      running = false;
      stopListening();
      out.running(false);
    },
  };
}

export async function openPortScanDialog(bauds: number[], log: (s: string) => void, use: (hit: PortHit) => void) {
  const ui = options.rust2d ? await loadRustUi() : null;
  if (ui?.open_port_scan && options.rust2d) return openPortScanRust(ui, bauds, log, use);
  return openPortScanTs(bauds, log, use);
}

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet, Suchen und Verbinden bleiben hier */
function openPortScanRust(ui: any, bauds: number[], log: (s: string) => void, use: (hit: PortHit) => void) {
  document.getElementById("usb-find-overlay")?.remove();
  let cb: ((json: string) => void) | null = null;
  const tell = (m: object) => cb?.(JSON.stringify(m));
  const ctl = portCtl(bauds, log, use, {
    status: text => tell({ status: text }),
    clear: () => tell({ clear: true }),
    hit: text => tell({ hit: text }),
    running: on => tell({ running: on }),
    remove: () => ui.close_port_scan(),
  });
  ui.open_port_scan(JSON.stringify(Object.fromEntries(keysWithPrefix("usb.").map(k => [k, t(k)]))), {
    bind: (f: (json: string) => void) => { cb = f; },
    start: () => void ctl.start(), use: ctl.use, cancel: ctl.cancel, close: ctl.close,
  });
}

function openPortScanTs(bauds: number[], log: (s: string) => void, use: (hit: PortHit) => void) {
  document.getElementById("usb-find-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "usb-find-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:460px;">
      <h3>${t("usb.title")}</h3>
      <div class="dlg-hint" style="color:var(--lt-amber, #ffb454);">${t("usb.warn")}</div>
      <div class="dlg-hint" id="usb-status"></div>
      <div id="usb-list" style="display:flex;flex-direction:column;gap:4px;"></div>
      <div class="dlg-buttons">
        <button type="button" class="btn-secondary" id="usb-close">${t("usb.close")}</button>
        <button type="button" class="btn-primary" id="usb-start">${t("usb.start")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const status = ov.querySelector<HTMLElement>("#usb-status")!;
  const list = ov.querySelector<HTMLElement>("#usb-list")!;
  const start = ov.querySelector<HTMLButtonElement>("#usb-start")!;
  const closeBtn = ov.querySelector<HTMLButtonElement>("#usb-close")!;
  let n = 0;
  const ctl = portCtl(bauds, log, use, {
    status: text => { status.textContent = text; },
    clear: () => { list.textContent = ""; n = 0; },
    hit: text => {
      const i = n++;
      const row = document.createElement("div");
      row.style.cssText = "display:flex;gap:8px;align-items:center;";
      const label = document.createElement("span");
      label.style.flex = "1";
      label.textContent = text;
      const b = document.createElement("button");
      b.type = "button";
      b.className = "btn-primary btn-compact";
      b.textContent = t("usb.use");
      b.onclick = () => ctl.use(i);
      row.append(label, b);
      list.appendChild(row);
    },
    running: on => { start.disabled = on; closeBtn.textContent = t(on ? "usb.cancel" : "usb.close"); },
    remove: () => ov.remove(),
  });
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ctl.close(); });
  closeBtn.onclick = ctl.cancel;
  start.onclick = () => void ctl.start();
}
