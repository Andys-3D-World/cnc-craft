/**
 * DOGBONES (Bearbeiten → Dogbones)
 *
 * Ein Fräser ist rund – in einer Innenecke bleibt immer ein Rest mit seinem Radius stehen, und ein eckiger
 * Zapfen passt dann nicht in die Tasche / den Schlitz. Hier bekommt jede solche Ecke einen Kreisausschnitt mit
 * Fräser-Radius, der genau bis in die Ecke reicht:
 *  - Dogbone: Kreismittelpunkt auf der Winkelhalbierenden (Ecke liegt auf dem Kreis)
 *  - T-Bone: Kreismittelpunkt auf einer der beiden Kanten (die andere Kante bleibt voll lang)
 * Welche Ecken? Die, die aus Sicht des Materials nach innen zeigen: Fräser innen (Loch, Tasche) → die Ecken der
 * Kontur; Fräser außen (Umriss, Insel in einer Tasche) → die einspringenden Ecken.
 * Nur Ecken bis zum eingestellten Winkel und mit genug langen Kanten (Rundungen bleiben, wie sie sind).
 */
import { app } from "./editorState";
import { selectedShapes } from "./selection";
import { Pt, Bounds, shapeToPaths, groupBounds } from "../shapeTransform";
import { addDogbones, type BoneOptions, type BoneResult } from "./dogboneCore";
export * from "./dogboneCore";
import { toolForShape } from "../toolLibrary";
import { t } from "../i18n/i18n";
import { hasNull } from "../importers/importRust";
import { dialogCalc } from "../dialogCalc";

const esc = (s: string) => s.replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c] as string));

// =====================================================================
// FENSTER
// =====================================================================

const KEY = "cnc_craft_dogbone";
const DEF: BoneOptions = { kind: "dogbone", tside: "long", radius: 1.5, extra: 0.05, maxAngle: 100, minEdge: 0.5 };

function load(): Omit<BoneOptions, "radius"> {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || "{}");
    const o: any = { ...DEF };
    for (const k of ["extra", "maxAngle", "minEdge"] as const) if (Number.isFinite(Number(s[k])) && Number(s[k]) >= 0) o[k] = Number(s[k]);
    if (s.kind === "dogbone" || s.kind === "tbone") o.kind = s.kind;
    if (s.tside === "long" || s.tside === "short") o.tside = s.tside;
    return o;
  } catch { return { ...DEF }; }
}

function previewSvg(r: BoneResult): string {
  const b: Bounds | null = groupBounds(r.shapes);
  if (!b) return "";
  const pad = Math.max(b.maxX - b.minX, b.maxY - b.minY) * 0.04 + 1;
  const X = (p: Pt) => (p.x - b.minX + pad).toFixed(2), Y = (p: Pt) => (b.maxY - p.y + pad).toFixed(2);
  const d = (pts: Pt[], close: boolean) => pts.map((p, i) => `${i ? "L" : "M"}${X(p)},${Y(p)}`).join("") + (close ? "Z" : "");
  const sw = Math.max(b.maxX - b.minX, b.maxY - b.minY) / 300;
  const outl = r.shapes.flatMap(s => shapeToPaths(s)).filter(p => p.pts.length >= 2).map(p => d(p.pts, p.closed)).join("");
  // Kreise mindestens gut sichtbar groß zeichnen
  const marks = r.marks.map(m => `<circle cx="${X(m.c)}" cy="${Y(m.c)}" r="${Math.max(m.r * 1.6, sw * 5).toFixed(2)}" fill="#ff9f1c33" stroke="#ff9f1c" stroke-width="${sw.toFixed(2)}"/>`).join("");
  return `<svg viewBox="0 0 ${(b.maxX - b.minX + 2 * pad).toFixed(2)} ${(b.maxY - b.minY + 2 * pad).toFixed(2)}">
    ${marks}<path d="${outl}" fill="none" stroke="#cfd3dc" stroke-width="${sw.toFixed(2)}"/></svg>`;
}

export function openDogboneDialog(log: (s: string) => void, done: () => void) {
  const st = app();
  const sel = selectedShapes();
  const src = (sel.length ? sel : st.shapes).filter((s: any) => s.type !== "image");
  if (!src.some((s: any) => (s.type === "polyline" && s.closed) || s.type === "rect")) { log(t("bone.none")); return; }
  const init = load();
  // Vorschlag: größter Fräser der betroffenen Formen (zu kleine Kreise ließen Material stehen)
  let tool: any = null;
  for (const s of src) { const tl = toolForShape(s); if (tl && (!tool || tl.diameter > tool.diameter)) tool = tl; }
  const radius = tool && tool.diameter > 0 ? tool.diameter / 2 : DEF.radius;

  document.getElementById("bone-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "bone-dialog-overlay";
  ov.className = "dlg-overlay";
  const num = (id: string, key: string, v: number, step: string, unitTxt = "mm") =>
    `<label class="dlg-row"><span>${t(key)}</span><span class="dlg-num"><input id="${id}" type="number" min="0" step="${step}" value="${v}"><em>${unitTxt}</em></span></label>`;
  const sel2 = (id: string, key: string, opts: [string, string][], v: string) =>
    `<label class="dlg-row"><span>${t(key)}</span><select id="${id}" class="prop-input" style="width:auto;">${opts.map(([k, l]) => `<option value="${k}" ${k === v ? "selected" : ""}>${t(l)}</option>`).join("")}</select></label>`;
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:620px;">
      <h3>◔ ${t("bone.title")}</h3>
      <div class="dlg-hint">${t(sel.length ? "bone.descSel" : "bone.descAll", { n: src.length })}</div>
      <div class="box-grid">
        <div class="box-fields">
          ${sel2("bn-kind", "bone.kind", [["dogbone", "bone.kind.dogbone"], ["tbone", "bone.kind.tbone"]], init.kind)}
          <div id="bn-tside-row">${sel2("bn-tside", "bone.tside", [["long", "bone.tside.long"], ["short", "bone.tside.short"]], init.tside)}</div>
          ${num("bn-radius", "bone.radius", radius, "0.05")}
          ${tool ? `<div class="dlg-hint" style="margin:0;">${t("bone.tool", { name: esc(tool.name), d: tool.diameter })}</div>` : ""}
          ${num("bn-extra", "bone.extra", init.extra, "0.01")}
          ${num("bn-angle", "bone.maxAngle", init.maxAngle, "1", "°")}
          ${num("bn-edge", "bone.minEdge", init.minEdge, "0.1")}
        </div>
        <div class="box-prev"><div id="bn-svg" style="flex:1;display:flex;"></div><div id="bn-info" class="dlg-hint"></div></div>
      </div>
      <div class="dlg-hint">${t("bone.hint")}</div>
      <div class="dlg-buttons">
        <button id="bn-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="bn-ok" class="btn-primary">✔ ${t("bone.apply")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = (id: string) => ov.querySelector("#" + id) as HTMLInputElement;
  const read = (): BoneOptions => {
    const n = (id: string, d: number) => { const v = parseFloat($(id).value); return Number.isFinite(v) && v >= 0 ? v : d; };
    return {
      kind: $("bn-kind").value === "tbone" ? "tbone" : "dogbone", tside: $("bn-tside").value === "short" ? "short" : "long",
      radius: n("bn-radius", radius), extra: n("bn-extra", DEF.extra), maxAngle: n("bn-angle", DEF.maxAngle), minEdge: n("bn-edge", DEF.minEdge)
    };
  };
  // in der App setzt Rust die Dogbones (editops.rs) und gibt die ganzen geänderten Formen zurück, sonst dogboneCore.ts.
  // Felder der Formen aus der Zeichnung dürfen null sein – nur die neuen Punkte und Markierungen nicht
  const calc = dialogCalc<BoneOptions, BoneResult>("dogbone_check", o => ({ src, o, full: true }), o => addDogbones(src, o), (r, o) => showResult(r, o),
    { usable: r => !hasNull(r.marks) && r.shapes.every((s: any) => !Array.isArray(s.points) || !hasNull(s.points)) });
  const preview = () => {
    const o = read();
    (ov.querySelector("#bn-tside-row") as HTMLElement).style.display = o.kind === "tbone" ? "" : "none";
    if (o.radius > 0) calc.request(o);
    else { calc.drop(); showResult(null, o); }
  };
  const showResult = (last: BoneResult | null, _o: BoneOptions) => {
    const box = ov.querySelector("#bn-svg") as HTMLElement;
    box.innerHTML = last ? previewSvg(last) : "";
    box.querySelector("svg")?.setAttribute("style", "width:100%;height:230px;");
    let info = last ? (last.corners ? t("bone.info", { n: last.corners }) : t("bone.found0")) : "";
    if (last?.tight) info += " " + t("bone.tight", { n: last.tight });
    ($("bn-info") as HTMLElement).textContent = info;
    $("bn-ok").disabled = !last || !last.corners;
  };
  ov.querySelectorAll("input, select").forEach(i => { i.addEventListener("input", preview); i.addEventListener("change", preview); });
  preview();
  const close = () => { calc.close(); ov.remove(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") $("bn-ok").click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $("bn-cancel").onclick = close;
  let applying = false;
  $("bn-ok").onclick = async () => {
    if (applying || $("bn-ok").disabled || !(read().radius > 0)) return;
    preview();
    applying = true;
    const got = await calc.settle().finally(() => { applying = false; });
    if (!got || !ov.isConnected || !got.r.corners) return;
    const last = got.r, o = got.o;
    try { localStorage.setItem(KEY, JSON.stringify({ kind: o.kind, tside: o.tside, extra: o.extra, maxAngle: o.maxAngle, minEdge: o.minEdge })); } catch { /* egal */ }
    close();
    const byId = new Map(last.shapes.map(s => [s.id, s]));
    st.shapes = st.shapes.map((s: any) => byId.get(s.id) || s);
    st.selectedShapeIds = last.shapes.map(s => s.id);
    log(t("bone.done", { n: last.corners, r: +(o.radius + o.extra).toFixed(3) }));
    done();
  };
  setTimeout(() => $("bn-radius").select(), 0);
}
