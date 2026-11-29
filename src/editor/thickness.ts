/**
 * MATERIALSTÄRKE ANPASSEN (Bearbeiten → Materialstärke)
 *
 * Ein Steckmodell ist für z. B. 3 mm gezeichnet, das Holz ist aber 3,6 mm dick. Hier werden nur die Schlitze und
 * Zapfen umgerechnet, alles andere bleibt gleich groß:
 *  - Schlitz / Zapfen in einer Kante: vier Ecken in U-Form (Wand – Boden – Wand), die beiden Wände stehen
 *    senkrecht auf dem Boden und zeigen in entgegengesetzte Richtung, der Boden ist ≈ alte Stärke breit.
 *    Beide Wände rücken um die halbe Differenz auseinander (bzw. zusammen) → Mitte bleibt, wo sie war
 *  - Rechteck-Loch, dessen eine Seite ≈ alte Stärke ist: wird in dieser Richtung breiter (bzw. schmaler)
 * Schlitz oder Zapfen? Das sagt die Drehrichtung an den Ecken (zeigen sie ins Material → Schlitz).
 * Nur geschlossene Konturen; Bögen in den Schlitzen (Rundungen) werden nicht erkannt.
 * Danach auf Wunsch der Schnittspalt wie im Box-Generator: Umriss kerf/2 nach außen, Löcher kerf/2 nach innen.
 */
import { app } from "./editorState";
import { selectedShapes } from "./selection";
import { Pt, Bounds, shapeToPaths, groupBounds } from "../shapeTransform";
import { adjustThickness, guessThickness, type ThickOptions, type ThickResult, type MarkKind } from "./thicknessCore";
export * from "./thicknessCore";
import { t } from "../i18n/i18n";
import { hasNull } from "../importers/importRust";
import { dialogCalc } from "../dialogCalc";

// =====================================================================
// FENSTER
// =====================================================================

const KEY = "cnc_craft_thickness";
const DEF: ThickOptions = { from: 3, to: 3.6, tol: 0.25, slots: true, tabs: true, holes: true, scale: 100, kerf: 0 };

function load(): ThickOptions {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    const o: any = { ...DEF };
    for (const k of ["from", "to", "tol", "scale", "kerf"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    for (const k of ["slots", "tabs", "holes"] as const) if (typeof s[k] === "boolean") o[k] = s[k];
    return o;
  } catch { return { ...DEF }; }
}

function previewSvg(r: ThickResult): string {
  const b: Bounds | null = groupBounds(r.shapes);
  if (!b) return "";
  const pad = Math.max(b.maxX - b.minX, b.maxY - b.minY) * 0.04 + 1;
  const X = (p: Pt) => (p.x - b.minX + pad).toFixed(2), Y = (p: Pt) => (b.maxY - p.y + pad).toFixed(2);
  const d = (pts: Pt[], close: boolean) => pts.map((p, i) => `${i ? "L" : "M"}${X(p)},${Y(p)}`).join("") + (close ? "Z" : "");
  const sw = Math.max(b.maxX - b.minX, b.maxY - b.minY) / 300;
  const outl = r.shapes.flatMap(s => shapeToPaths(s)).filter(p => p.pts.length >= 2).map(p => d(p.pts, p.closed)).join("");
  const col: Record<MarkKind, string> = { slot: "#ff9f1c", tab: "#3ec6ff", hole: "#ff5c8a" };
  const marks = r.marks.map(mk => `<path d="${d(mk.pts, false)}" fill="none" stroke="${col[mk.kind]}" stroke-width="${(sw * 4).toFixed(2)}" stroke-linejoin="round"/>`).join("");
  return `<svg viewBox="0 0 ${(b.maxX - b.minX + 2 * pad).toFixed(2)} ${(b.maxY - b.minY + 2 * pad).toFixed(2)}">
    <path d="${outl}" fill="none" stroke="#cfd3dc" stroke-width="${sw.toFixed(2)}"/>${marks}</svg>`;
}

export function openThicknessDialog(log: (s: string) => void, done: () => void) {
  const st = app();
  const sel = selectedShapes();
  const src = (sel.length ? sel : st.shapes).filter((s: any) => s.type !== "image");
  if (!src.some((s: any) => (s.type === "polyline" && s.closed) || s.type === "rect")) { log(t("thick.none")); return; }
  const init = load();
  const guess = guessThickness(src);

  document.getElementById("thick-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "thick-dialog-overlay";
  ov.className = "dlg-overlay";
  const num = (id: string, key: string, v: number, step: string, unitTxt = "mm") =>
    `<label class="dlg-row"><span>${t(key)}</span><span class="dlg-num"><input id="${id}" type="number" min="0" step="${step}" value="${v}"><em>${unitTxt}</em></span></label>`;
  const chk = (id: string, key: string, on: boolean, color: string) =>
    `<label class="dlg-row" style="cursor:pointer;"><span><i style="display:inline-block;width:10px;height:10px;border-radius:2px;background:${color};margin-right:6px;"></i>${t(key)}</span><input id="${id}" type="checkbox" ${on ? "checked" : ""} style="width:auto;"></label>`;
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:620px;">
      <h3>▥ ${t("thick.title")}</h3>
      <div class="dlg-hint">${t(sel.length ? "thick.descSel" : "thick.descAll", { n: src.length })}</div>
      <div class="box-grid">
        <div class="box-fields">
          ${num("th-from", "thick.from", init.from, "0.1")}
          ${guess !== null ? `<button type="button" id="th-guess" class="btn-secondary btn-compact">${t("thick.guess", { v: guess })}</button>` : ""}
          ${num("th-to", "thick.to", init.to, "0.1")}
          ${num("th-tol", "thick.tol", init.tol, "0.05")}
          ${chk("th-slots", "thick.slots", init.slots, "#ff9f1c")}
          ${chk("th-tabs", "thick.tabs", init.tabs, "#3ec6ff")}
          ${chk("th-holes", "thick.holes", init.holes, "#ff5c8a")}
          ${num("th-scale", "thick.scale", init.scale, "1", "%")}
          ${num("th-kerf", "box.kerf", init.kerf, "0.01", "")}
        </div>
        <div class="box-prev"><div id="th-svg" style="flex:1;display:flex;"></div><div id="th-info" class="dlg-hint"></div></div>
      </div>
      <div class="dlg-hint">${t("thick.hint")}</div>
      <div class="dlg-buttons">
        <button id="th-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="th-ok" class="btn-primary">✔ ${t("thick.apply")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = (id: string) => ov.querySelector("#" + id) as HTMLInputElement;
  const read = (): ThickOptions => {
    const n = (id: string, d: number) => { const v = parseFloat($(id).value); return Number.isFinite(v) && v >= 0 ? v : d; };
    return {
      from: n("th-from", DEF.from), to: n("th-to", DEF.to), tol: n("th-tol", DEF.tol), scale: n("th-scale", 100) || 100, kerf: n("th-kerf", 0),
      slots: $("th-slots").checked, tabs: $("th-tabs").checked, holes: $("th-holes").checked
    };
  };
  // in der App rechnet Rust (editops.rs) und gibt die ganzen geänderten Formen zurück, sonst thicknessCore.ts.
  // Felder der Formen aus der Zeichnung dürfen null sein – nur die neuen Punkte und Markierungen nicht; guess bleibt aus dem Fenster
  type Got = { result: ThickResult; guess: number | null };
  const calc = dialogCalc<ThickOptions, Got>("thickness_check", o => ({ src, o, full: true }), o => ({ result: adjustThickness(src, o), guess }), (r, o) => showResult(r.result, o),
    { usable: r => !hasNull(r.result.marks) && r.result.shapes.every((s: any) => !Array.isArray(s.points) || !hasNull(s.points)) });
  const valid = (o: ThickOptions) => o.from > 0 && o.to > 0;
  const preview = () => {
    const o = read();
    if (valid(o)) calc.request(o);
    else { calc.drop(); showResult(null, o); }
  };
  const showResult = (last: ThickResult | null, o: ThickOptions) => {
    const box = ov.querySelector("#th-svg") as HTMLElement;
    box.innerHTML = last ? previewSvg(last) : "";
    box.querySelector("svg")?.setAttribute("style", "width:100%;height:230px;");
    const total = last ? last.slots + last.tabs + last.holes : 0;
    let info = last ? t("thick.info", { s: last.slots, t: last.tabs, h: last.holes }) : "";
    if (last && !total) info = t("thick.found0", { v: o.from });
    if (last?.tight) info += " " + t("thick.tight", { n: last.tight });
    ($("th-info") as HTMLElement).textContent = info;
    $("th-ok").disabled = !last || (!total && !(o.kerf > 0) && Math.abs(o.scale - 100) < 1e-9);
  };
  ov.querySelectorAll("input").forEach(i => i.addEventListener("input", preview));
  const gb = ov.querySelector("#th-guess") as HTMLElement | null;
  if (gb) gb.onclick = () => { $("th-from").value = String(guess); preview(); };
  preview();
  const close = () => { calc.close(); ov.remove(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") $("th-ok").click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $("th-cancel").onclick = close;
  let applying = false;
  $("th-ok").onclick = async () => {
    if (applying || $("th-ok").disabled || !valid(read())) return;
    preview();
    applying = true;
    const got = await calc.settle().finally(() => { applying = false; });
    if (!got || !ov.isConnected) return;
    const last = got.r.result, o = got.o;
    const total = last.slots + last.tabs + last.holes;
    if (!total && !(o.kerf > 0) && Math.abs(o.scale - 100) < 1e-9) return;
    try { localStorage.setItem(KEY, JSON.stringify(o)); } catch { /* egal */ }
    close();
    const byId = new Map(last.shapes.map(s => [s.id, s]));
    st.shapes = st.shapes.map((s: any) => byId.get(s.id) || s);
    st.selectedShapeIds = last.shapes.map(s => s.id);
    log(t("thick.done", { s: last.slots, t: last.tabs, h: last.holes, v: o.to }));
    done();
  };
  setTimeout(() => $("th-to").select(), 0);
}
