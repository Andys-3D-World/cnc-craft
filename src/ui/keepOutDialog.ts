/**
 * SPERRZONE: Gewählte Rechtecke/Kreise werden zu Sperrzonen (nicht gefräst, im G-Code umfahren per Z) – oder wieder normal.
 * Bleiben Formen in der Zeichnung: Zeichnen, Verschieben, Speichern und Rückgängig laufen wie bei allen Formen.
 * Mit dem Schalter „Rust“ zeichnet Rust das Fenster (src-ui/keepw.rs), sonst entsteht es hier als HTML – beide gleich;
 * Prüfen, Setzen und Merken bleiben hier.
 */
import { t } from "../i18n/i18n";
import { state } from "../main";
import { isKeepOut, keepValues, KEEP_HEIGHT, KEEP_MARGIN } from "../keepOut";
import { isClosedShape } from "../shapeTransform";
import { options } from "../editor/editorState";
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
  /** Eingaben aus dem Fenster – für beide Fenster gleich */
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
  // Texte aus den Sprachpaketen (eigene Pakete laufen durch safeText) – im Fenster als HTML wie bisher
  const texts = Object.fromEntries(["ko.title", "ko.hint", "ko.height", "ko.margin", "ko.cancel", "ko.remove", "ko.apply"].map(k => [k, t(k)]));
  const ui = options.rust2d ? await loadRustUi() : null;
  out = ui?.open_keepout && options.rust2d ? keepRust(ui, texts, hv, mv, anyOn, ctl) : keepTs(texts, hv, mv, anyOn, ctl);
  showSafe();
}

/** Was das Fenster anzeigt – im bisherigen Fenster das DOM, im Rust-Fenster eine Meldung an Rust */
type KOut = { safe(text: string): void; remove(): void };
type KCtl = { input(id: string, raw: string): void; ok(): void; remove(): void; close(): void };

/** Rust-Fenster (Schalter „Rust“): Rust zeichnet das Fenster, Prüfen und Setzen bleiben hier */
function keepRust(ui: any, texts: Record<string, string>, h: string, m: string, anyOn: boolean, ctl: KCtl): KOut {
  let cb: ((json: string) => void) | null = null;
  ui.open_keepout(JSON.stringify(texts), JSON.stringify({ h, m, anyOn }), { bind: (f: (json: string) => void) => { cb = f; }, input: ctl.input, ok: ctl.ok, remove: ctl.remove, close: ctl.close });
  return {
    safe: text => cb?.(JSON.stringify({ safe: text })),
    remove: () => ui.close_keepout(),
  };
}

function keepTs(tx: Record<string, string>, hv: string, mv: string, anyOn: boolean, ctl: KCtl): KOut {
  const ov = document.createElement("div");
  ov.id = "keepout-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:440px;">
      <h3>${tx["ko.title"]}</h3>
      <div class="dlg-hint">${tx["ko.hint"]}</div>
      <label class="dlg-row"><span>${tx["ko.height"]}</span><span class="dlg-num"><input id="ko-height" type="number" step="1" min="-100" max="500"><em>mm</em></span></label>
      <label class="dlg-row"><span>${tx["ko.margin"]}</span><span class="dlg-num"><input id="ko-margin" type="number" step="1" min="0" max="100"><em>mm</em></span></label>
      <div class="dlg-hint" id="ko-safe"></div>
      <div class="dlg-buttons">
        <button type="button" class="btn-secondary" id="ko-cancel">${tx["ko.cancel"]}</button>
        ${anyOn ? `<button type="button" class="btn-secondary" id="ko-remove">${tx["ko.remove"]}</button>` : ""}
        <button type="button" class="btn-primary" id="ko-ok">${tx["ko.apply"]}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const q = <T extends HTMLElement>(id: string) => ov.querySelector<T>("#" + id)!;
  const h = q<HTMLInputElement>("ko-height"), m = q<HTMLInputElement>("ko-margin");
  h.value = hv;
  m.value = mv;
  h.oninput = () => ctl.input("ko-height", h.value);
  m.oninput = () => ctl.input("ko-margin", m.value);
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") ctl.close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) ctl.close(); });
  q("ko-cancel").onclick = ctl.close;
  q("ko-ok").onclick = ctl.ok;
  const rm = ov.querySelector<HTMLElement>("#ko-remove");
  if (rm) rm.onclick = ctl.remove;
  h.focus();
  h.select();
  return {
    safe: text => { q("ko-safe").textContent = text; },
    remove: () => ov.remove(),
  };
}
