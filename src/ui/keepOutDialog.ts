/**
 * SPERRZONE: Gewählte Rechtecke/Kreise werden zu Sperrzonen (nicht gefräst, im G-Code umfahren per Z) – oder wieder normal.
 * Bleiben Formen in der Zeichnung: Zeichnen, Verschieben, Speichern und Rückgängig laufen wie bei allen Formen.
 * Das Fenster zeichnet Rust (src-ui/keepw.rs); Prüfen, Setzen und Merken bleiben hier.
 */
import { t } from "../i18n/i18n";
import { state } from "../main";
import { isKeepOut, keepValues, KEEP_HEIGHT, KEEP_MARGIN } from "../keepOut";
import { isClosedShape } from "../shapeTransform";
import { loadRustUi } from "../rustUi";

const KEY = "cnc_craft_keepout_defaults";

function defaults(): { height: number; margin: number } {
  try {
    const d = JSON.parse(localStorage.getItem(KEY) || "null");
    if (d && Number.isFinite(d.height) && Number.isFinite(d.margin)) return { height: d.height, margin: d.margin };
  } catch { /* Standard */ }
  return { height: KEEP_HEIGHT, margin: KEEP_MARGIN };
}

export async function openKeepOutDialog(log: (s: string) => void, onChange: () => void) {
  const ids = new Set(state.selectedShapeIds);
  const sel = state.shapes.filter((s: any) => ids.has(s.id));
  const usable = sel.filter(isClosedShape); // gezeichnete Rechtecke sind geschlossene Polylinien
  if (!usable.length) { log(t("ko.selectFirst")); return; }
  const v = isKeepOut(usable[0]) ? keepValues(usable[0]) : defaults();
  const anyOn = usable.some(isKeepOut);

  document.getElementById("keepout-overlay")?.remove();
  // eslint-disable-next-line prefer-const
  let out: KOut;
  let hv = String(v.height), mv = String(v.margin);
  const showSafe = () => {
    const a = parseFloat(hv), b = parseFloat(mv);
    out.safe(Number.isFinite(a) && Number.isFinite(b) ? t("ko.safe", { z: (a + b).toFixed(1) }) : "");
  };
  const close = () => out.remove();
  /** Eingaben aus dem Fenster */
  const ctl: KCtl = {
    input: (id, raw) => { if (id === "ko-height") hv = raw; else if (id === "ko-margin") mv = raw; else return; showSafe(); },
    close,
    ok: () => {
      const height = parseFloat(hv), margin = parseFloat(mv);
      if (!Number.isFinite(height) || !Number.isFinite(margin) || margin < 0) { out.safe(t("ko.bad")); return; }
      usable.forEach((s: any) => { s.keepOut = { height, margin }; });
      try { localStorage.setItem(KEY, JSON.stringify({ height, margin })); } catch { /* nur Komfort */ }
      log(t("ko.applied", { n: usable.length, z: (height + margin).toFixed(1) }));
      close();
      onChange();
    },
    remove: () => {
      if (!anyOn) return;
      usable.forEach((s: any) => { delete s.keepOut; });
      log(t("ko.removed", { n: usable.length }));
      close();
      onChange();
    },
  };
  // Texte aus den Sprachpaketen (eigene Pakete laufen durch safeText) – im Fenster als HTML
  const texts = Object.fromEntries(["ko.title", "ko.hint", "ko.height", "ko.margin", "ko.cancel", "ko.remove", "ko.apply"].map(k => [k, t(k)]));
  out = keepRust(await loadRustUi(), texts, hv, mv, anyOn, ctl);
  showSafe();
}

/** Was das Fenster anzeigt – eine Meldung an Rust */
type KOut = { safe(text: string): void; remove(): void };
type KCtl = { input(id: string, raw: string): void; ok(): void; remove(): void; close(): void };

/** Rust zeichnet das Fenster, Prüfen und Setzen bleiben hier */
function keepRust(ui: any, texts: Record<string, string>, h: string, m: string, anyOn: boolean, ctl: KCtl): KOut {
  let cb: ((json: string) => void) | null = null;
  ui.open_keepout(JSON.stringify(texts), JSON.stringify({ h, m, anyOn }), { bind: (f: (json: string) => void) => { cb = f; }, input: ctl.input, ok: ctl.ok, remove: ctl.remove, close: ctl.close });
  return {
    safe: text => cb?.(JSON.stringify({ safe: text })),
    remove: () => ui.close_keepout(),
  };
}
