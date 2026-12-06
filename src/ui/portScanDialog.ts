/**
 * USB-SUCHE: Fenster für die Suche nach GRBL-Steuerungen an den USB-Ports.
 *
 * Startet erst nach dem Klick im Fenster (mit Hinweis): Das Öffnen eines Ports setzt viele Boards zurück.
 * Portnamen kommen vom Gerät → nur als Text einsetzen. Das Fenster zeichnet Rust (src-ui).
 */
import { listen } from "@tauri-apps/api/event";
import { t, keysWithPrefix } from "../i18n/i18n";
import { portScan, portScanCancel, PortHit } from "../machine";
import { loadRustUi } from "../rustUi";

/** Was das Fenster anzeigt – eine Meldung an das Rust-Fenster */
type POut = {
  status(text: string): void;
  clear(): void;
  hit(text: string): void;
  running(on: boolean): void;
  remove(): void;
};

/** Suchen, Abbrechen, Verwenden */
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
  return openPortScanRust((await loadRustUi())!, bauds, log, use);
}

/** Rust-Fenster: Rust zeichnet, Suchen und Verbinden bleiben hier */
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
