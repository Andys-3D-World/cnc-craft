/**
 * FENSTER „3D-KÖRPER“ (Rechnung in editor/body3d.ts)
 *
 * Geschlossene Formen auswählen → „Auswahl hochziehen“: ein neuer Schritt in der Zeitleiste. Jeder Schritt nimmt die
 * Fläche dazu (Aufbauen) oder weg (Ausschneiden), ab einer Höhe um eine Höhe (negativ = nach unten). Vorschlag:
 * der erste Schritt baut die Platte in Materialdicke auf, jeder weitere schneidet 5 mm von der Oberkante aus.
 * Die Schritte hängen an der ersten Profil-Form (s.feat3d) – sie werden mit dem Projekt gespeichert, sind Teil von
 * Rückgängig und folgen jeder Änderung der Skizze. Live-Vorschau rechts, Speichern als binäres STL (Pfad aus dem Dialog,
 * danach nie verändern).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { app, options } from "../editor/editorState";
import { selectedShapes } from "../editor/selection";
import { MM_TO_PIXEL, createPolyline, isClosedShape, newId } from "../shapeTransform";
import { Viewer3D } from "../view3d/viewer3d";
import { regionOf, shellBounds, shellMeshes, stlBinary, type Shell } from "../view3d/solid";
import { bodyShells, topOf, volume, zRange, type EvalFeat, type Feature, type FeatOp } from "../editor/body3d";
import { bodyPlan, featsForRust } from "../editor/body3dRust";
import { solidInRust } from "../view3d/solidRust";
import { isMill } from "../machineMode";
import { getTools, CONE_TYPES } from "../toolLibrary";
import { getStock } from "../stock";
import { checkpoint } from "../editor/history";

type Entry = { f: Feature; owner: any };

/** Alle Schritte der Zeichnung in ihrer Reihenfolge */
export function allFeatures(): Entry[] {
  const out: Entry[] = [];
  for (const s of app().shapes) for (const f of (s.feat3d as Feature[] | undefined) || []) out.push({ f, owner: s });
  return out.sort((a, b) => a.f.seq - b.f.seq);
}

/** Schritt → Fläche und Höhen (fehlende Profil-Formen fallen weg) */
function evalFeat(f: Feature, byId: Map<string, any>): EvalFeat & { missing: number } {
  const shapes = f.profile.map(id => byId.get(id)).filter(s => s && isClosedShape(s));
  const [z0, z1] = zRange(f);
  const edge = f.edge && f.edge.size > 0 ? f.edge : undefined;
  return { op: f.op, z0, z1, region: shapes.length ? regionOf(shapes) : [], missing: f.profile.length - shapes.length, edge };
}

export function bodyNow(): Shell[] {
  const byId = new Map<string, any>(app().shapes.map((s: any) => [s.id, s]));
  return bodyShells(allFeatures().filter(e => !e.f.off).map(e => evalFeat(e.f, byId)));
}

const num = (v: number) => String(+v.toFixed(3));

type BodyRow = { no: number; on: boolean; op: FeatOp; z0: string; h: string; edge: string; esize: string; hint: string };
type BodyStatus = { info: string; stlOff: boolean; millOff: boolean };

/**
 * Rechnung und Daten des Fensters (für das bisherige Fenster und das Rust-Fenster gleich): Zeilen und Stand gehen an
 * show, die Aktionen arbeiten auf den Schritten der zuletzt gezeigten Liste (Nummer = Platz in dieser Liste).
 */
function bodyCtl(log: (s: string) => void, redraw: () => void, viewer: () => Viewer3D | null,
  show: { rows: (r: BodyRow[]) => void; status: (s: BodyStatus) => void }) {
  let shells: Shell[] = [];
  let first = true;
  let entries: Entry[] = [];
  const byIdNow = () => new Map<string, any>(app().shapes.map((s: any) => [s.id, s]));
  const rebuild = () => {
    shells = bodyNow();
    const v3 = viewer();
    if (v3?.ok) v3.setMeshes(shellMeshes(shells), !first);
    first = false;
    const b = shellBounds(shells);
    const byId = byIdNow();
    const v = volume(allFeatures().filter(e => !e.f.off).map(e => evalFeat(e.f, byId)));
    show.status({
      info: !v3?.ok ? t("v3d.noGl")
        : b ? t("body.info", { w: (b.x1 - b.x0).toFixed(1), d: (b.y1 - b.y0).toFixed(1), h: (b.z1 - b.z0).toFixed(1), v: (v / 1000).toFixed(1) }) : t("body.empty"),
      stlOff: !shells.length, millOff: !shells.length || !isMill(),
    });
    redraw();
  };
  const list = () => {
    const byId = byIdNow();
    entries = allFeatures();
    show.rows(entries.map((e, i) => {
      const f = e.f, ev = evalFeat(f, byId);
      return {
        no: i + 1, on: !f.off, op: f.op, z0: num(f.z0), h: num(f.h), edge: f.edge?.kind || "", esize: num(f.edge?.size || 1),
        hint: `${t("body.profile", { n: f.profile.length - ev.missing })}${ev.missing ? " · ⚠ " + t("body.missing", { n: ev.missing }) : ""}${!ev.region.length ? " · ⚠ " + t("body.noArea") : ""}`,
      };
    }));
  };
  const feat = (i: number) => entries[i]?.f;
  return {
    list, rebuild,
    on: (i: number, b: boolean) => { const f = feat(i); if (!f) return; f.off = !b || undefined; if (!f.off) delete f.off; rebuild(); },
    op: (i: number, v: string) => { const f = feat(i); if (!f) return; f.op = v as FeatOp; rebuild(); },
    /** Höhe oder „ab“: nur gültige Zahlen (Höhe nicht 0), Komma geht auch */
    num: (i: number, key: "z0" | "h", text: string) => {
      const f = feat(i), v = parseFloat(text.replace(",", "."));
      if (f && Number.isFinite(v) && (key !== "h" || v !== 0)) { f[key] = v; rebuild(); }
    },
    /** Kante: keine, Fase oder Rundung mit Größe (ungültig = 1 mm); Rückgabe: gibt es eine Kante */
    edge: (i: number, kind: string, sizeText: string) => {
      const f = feat(i);
      if (!f) return false;
      const size = parseFloat(sizeText.replace(",", "."));
      if (!kind) delete f.edge;
      else f.edge = { kind: kind as "chamfer" | "round", size: Number.isFinite(size) && size > 0 ? size : 1 };
      rebuild();
      return !!f.edge;
    },
    del: (i: number) => {
      const e = entries[i];
      if (!e) return;
      e.owner.feat3d = (e.owner.feat3d as Feature[]).filter(x => x !== e.f);
      if (!e.owner.feat3d.length) delete e.owner.feat3d;
      releaseSketch();
      checkpoint();
      list(); rebuild();
    },
    add: () => { if (addFromSelection(log)) { checkpoint(); list(); rebuild(); } },
    mill: async () => { if (await makeMillShapes(log)) { checkpoint(); redraw(); } },
    stl: async () => {
      if (!shells.length) return;
      try {
        const p = await save({ title: t("body.saveTitle"), defaultPath: "cnc-craft-body.stl", filters: [{ name: "STL", extensions: ["stl"] }] });
        if (!p) return;
        // in the app the triangles come from Rust (solid.rs, solid_check), without Rust from the window
        const byId = byIdNow();
        const out = await solidInRust({ op: "body", feats: featsForRust(allFeatures().filter(e => !e.f.off).map(e => evalFeat(e.f, byId))) }, shells);
        const data = stlBinary(out);
        await writeFile(String(p), data);
        log(t("stl.saved", { n: (data.length - 84) / 50, p: String(p) }));
      } catch (e) {
        log(`${t("log.error")} ${e}`);
      }
    },
  };
}

/** Fenster öffnen; addSelection: die ausgewählten geschlossenen Formen gleich als neuen Schritt anlegen */
export function openBodyDialog(log: (s: string) => void, addSelection: boolean, redraw: () => void) {
  if (addSelection && !addFromSelection(log)) { if (!allFeatures().length) return; }
  else if (!addSelection && !allFeatures().length && !selectedShapes().some(isClosedShape)) { log(t("body.none")); return; }
  if (options.rust2d) {
    // Rust-Fenster (src-ui/body.rs); ohne Rust das bisherige
    void loadRustUi().then(ui => (ui?.open_body ? openBodyRust(ui, log, redraw) : openBodyTs(log, redraw)));
    return;
  }
  openBodyTs(log, redraw);
}

function openBodyRust(ui: any, log: (s: string) => void, redraw: () => void) {
  document.getElementById("body-dialog-overlay")?.remove();
  const texts = Object.fromEntries([...keysWithPrefix("body."), "dlg.close"].map(k => [k, t(k)]));
  let cb: ((json: string) => void) | null = null;
  let viewer: Viewer3D | null = null;
  const ctl = bodyCtl(log, redraw, () => viewer, {
    rows: r => cb?.(JSON.stringify({ rows: r })),
    status: s => cb?.(JSON.stringify({ status: s })),
  });
  ui.open_body(JSON.stringify(texts), JSON.stringify({ addOff: !selectedShapes().some(isClosedShape) }), {
    bind: (f: (json: string) => void) => { cb = f; },
    start: () => {
      const cv = document.getElementById("body-cv") as HTMLCanvasElement | null;
      if (cv) viewer = new Viewer3D(cv);
      ctl.list(); ctl.rebuild();
    },
    on: ctl.on, op: ctl.op, num: ctl.num, edge: ctl.edge, del: ctl.del, add: ctl.add,
    mill: () => void ctl.mill(), stl: () => void ctl.stl(),
    close: () => { viewer?.destroy(); checkpoint(); },
  });
}

function openBodyTs(log: (s: string) => void, redraw: () => void) {
  document.getElementById("body-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "body-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:min(960px, calc(100vw - 32px));">
      <h3>🧊 ${t("body.title")}</h3>
      <div class="dlg-hint">${t("body.desc")}</div>
      <div style="display:grid;grid-template-columns:minmax(300px, 400px) 1fr;gap:12px;align-items:start;">
        <div style="display:flex;flex-direction:column;gap:6px;">
          <div id="body-list" style="display:flex;flex-direction:column;gap:6px;max-height:min(380px, calc(100vh - 320px));overflow:auto;"></div>
          <button id="body-add" class="btn-secondary">＋ ${t("body.add")}</button>
          <div class="dlg-hint">${t("body.hint")}</div>
        </div>
        <div style="display:flex;flex-direction:column;gap:6px;">
          <canvas id="body-cv" style="width:100%;height:min(420px, calc(100vh - 300px));border-radius:10px;cursor:grab;display:block;"></canvas>
          <div id="body-info" class="dlg-hint"></div>
        </div>
      </div>
      <div class="dlg-buttons">
        <button id="body-close" class="btn-secondary">${t("dlg.close")}</button>
        <button id="body-mill" class="btn-secondary" title="${t("body.millTip")}">⚙ ${t("body.mill")}</button>
        <button id="body-stl" class="btn-primary">💾 ${t("body.save")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <E extends HTMLElement>(id: string) => ov.querySelector("#" + id) as E;
  const viewer = new Viewer3D($<HTMLCanvasElement>("body-cv"));
  const ctl = bodyCtl(log, redraw, () => viewer, {
    status: st => {
      $<HTMLElement>("body-info").textContent = st.info;
      $<HTMLButtonElement>("body-stl").disabled = st.stlOff;
      $<HTMLButtonElement>("body-mill").disabled = st.millOff;
    },
    rows: rows => {
      const box = $<HTMLElement>("body-list");
      box.textContent = "";
      rows.forEach((r, i) => {
        const row = document.createElement("div");
        row.className = "dlg-row";
        row.style.cssText = "flex-wrap:wrap;gap:6px;padding:6px;border:1px solid var(--border-color);border-radius:8px;";
        row.innerHTML = `
        <label style="display:flex;align-items:center;gap:6px;flex:1;min-width:0;">
          <input type="checkbox" class="b-on" title="${t("body.onTip")}"> <b>${r.no}.</b>
          <select class="b-op" style="width:auto;min-width:130px;"><option value="join">${t("body.op.join")}</option><option value="cut">${t("body.op.cut")}</option></select>
        </label>
        <button class="b-del btn-secondary" title="${t("body.delete")}" style="padding:2px 8px;margin-left:auto;">✕</button>
        <span style="display:flex;gap:10px;flex-basis:100%;">
          <span class="dlg-num">${t("body.from")} <input class="b-z0" type="number" step="0.5" style="width:70px;"><em style="width:auto;">mm</em></span>
          <span class="dlg-num">${t("body.h")} <input class="b-h" type="number" step="0.5" style="width:70px;"><em style="width:auto;">mm</em></span>
        </span>
        <span style="display:flex;gap:10px;flex-basis:100%;align-items:center;" title="${t("body.edgeTip")}">
          <span class="dlg-num">${t("body.edge")} <select class="b-edge" style="width:auto;"><option value="">${t("body.edge.none")}</option><option value="chamfer">${t("body.edge.chamfer")}</option><option value="round">${t("body.edge.round")}</option></select></span>
          <span class="dlg-num b-esize-wrap"><input class="b-esize" type="number" min="0.1" step="0.5" style="width:60px;"><em style="width:auto;">mm</em></span>
        </span>
        <span class="dlg-hint" style="flex-basis:100%;margin:0;">${r.hint}</span>`;
        const q = <E extends HTMLElement>(c: string) => row.querySelector("." + c) as E;
        q<HTMLInputElement>("b-on").checked = r.on;
        q<HTMLSelectElement>("b-op").value = r.op;
        q<HTMLInputElement>("b-z0").value = r.z0;
        q<HTMLInputElement>("b-h").value = r.h;
        q<HTMLSelectElement>("b-edge").value = r.edge;
        q<HTMLInputElement>("b-esize").value = r.esize;
        q<HTMLElement>("b-esize-wrap").style.visibility = r.edge ? "visible" : "hidden";
        const setEdge = () => {
          const has = ctl.edge(i, q<HTMLSelectElement>("b-edge").value, q<HTMLInputElement>("b-esize").value);
          q<HTMLElement>("b-esize-wrap").style.visibility = has ? "visible" : "hidden";
        };
        q<HTMLSelectElement>("b-edge").onchange = setEdge;
        q<HTMLInputElement>("b-esize").addEventListener("input", setEdge);
        q<HTMLInputElement>("b-on").onchange = () => ctl.on(i, q<HTMLInputElement>("b-on").checked);
        q<HTMLSelectElement>("b-op").onchange = () => ctl.op(i, q<HTMLSelectElement>("b-op").value);
        q<HTMLInputElement>("b-z0").addEventListener("input", () => ctl.num(i, "z0", q<HTMLInputElement>("b-z0").value));
        q<HTMLInputElement>("b-h").addEventListener("input", () => ctl.num(i, "h", q<HTMLInputElement>("b-h").value));
        q<HTMLButtonElement>("b-del").onclick = () => ctl.del(i);
        box.appendChild(row);
      });
    },
  });

  $<HTMLButtonElement>("body-add").disabled = !selectedShapes().some(isClosedShape);
  $<HTMLButtonElement>("body-add").onclick = ctl.add;
  ctl.list();
  ctl.rebuild();

  const close = () => { viewer.destroy(); ov.remove(); checkpoint(); };
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $<HTMLElement>("body-close").onclick = close;
  $<HTMLElement>("body-mill").onclick = () => void ctl.mill();
  $<HTMLElement>("body-stl").onclick = () => void ctl.stl();
}

/** Neuer Schritt aus der Auswahl: erster = Aufbauen in Materialdicke, sonst Ausschneiden 5 mm ab Oberkante */
function addFromSelection(log: (s: string) => void): boolean {
  const sel = selectedShapes().filter(isClosedShape);
  if (!sel.length) { log(t("body.selectClosed")); return false; }
  const all = allFeatures();
  const byId = new Map<string, any>(app().shapes.map((s: any) => [s.id, s]));
  const top = topOf(all.filter(e => !e.f.off).map(e => evalFeat(e.f, byId)));
  const thick = Number(getStock().thick) > 0 ? Number(getStock().thick) : 10;
  const op: FeatOp = all.length && top > 0 ? "cut" : "join";
  const f: Feature = {
    id: "f-" + newId(), seq: (all.length ? Math.max(...all.map(e => e.f.seq)) : 0) + 1, op,
    z0: op === "join" ? 0 : top, h: op === "join" ? thick : -Math.min(5, top), profile: sel.map(s => s.id)
  };
  const owner = sel[0];
  owner.feat3d = [...(owner.feat3d || []), f];
  log(t(op === "join" ? "body.addedJoin" : "body.addedCut", { n: sel.length }));
  return true;
}

/** Formen, die zu keinem Schritt mehr gehören, werden wieder normal gefräst */
function releaseSketch() {
  const used = new Set(allFeatures().flatMap(e => e.f.profile));
  for (const s of app().shapes) if (s.noMill && !used.has(s.id)) delete s.noMill;
}

/**
 * Fräsformen aus dem Körper erzeugen (Rechnung: millPlan in body3d.ts). Die Oberkante des Körpers liegt auf Z 0
 * (Material-Oberseite), Tiefen negativ wie bei jeder Form. Vorher erzeugte Fräsformen (from3d) werden ersetzt,
 * die Skizzen-Formen werden „nicht fräsen“ (noMill, grau gestrichelt). Erhebungen: drumherum wird je Höhe eine Tasche
 * gefräst, die Erhebung ist deren Insel (islandFor = nur diese Tasche).
 */
async function makeMillShapes(log: (s: string) => void): Promise<boolean> {
  const st = app();
  const entries = allFeatures().filter(e => !e.f.off);
  const byId = new Map<string, any>(st.shapes.map((s: any) => [s.id, s]));
  const feats = entries.map(e => evalFeat(e.f, byId));
  const plan = await bodyPlan(feats); // in the app the milling plan comes from Rust (body3d.rs), without Rust from the window
  if (!plan.ops.length) { log(t("body.millNone")); return false; }
  const gid = "grp-3d-" + newId();
  // Fasen: V-Fräser aus der Bibliothek (der erste passende), sonst Hinweis
  const vbit = getTools().find(tl => CONE_TYPES.includes(tl.type) && tl.angle > 0 && tl.angle < 180 && tl.type !== "drill" && tl.type !== "spotdrill");
  const made = plan.ops.map(o => createPolyline(o.ring.map(([x, y]) => ({ x: x * MM_TO_PIXEL, y: y * MM_TO_PIXEL })), true, o.mode,
    o.mode === "chamfer"
      ? { groupId: gid, millingDepth: -+(o.width || 1).toFixed(4), from3d: true, chamferW: o.width, chamferSide: o.side, ...(vbit ? { toolId: vbit.id } : {}) }
      : { groupId: gid, millingDepth: -+o.depth.toFixed(4), from3d: true }));
  // Inseln gelten nur für ihre eigene Tasche (cam.ts → islandFor)
  const byKey = new Map<string, string>();
  plan.ops.forEach((o, i) => { if (o.key) byKey.set(o.key, made[i].id); });
  plan.ops.forEach((o, i) => { if (o.islandOf && byKey.has(o.islandOf)) made[i].islandFor = [byKey.get(o.islandOf)]; });
  const sketch = new Set(entries.flatMap(e => e.f.profile));
  st.shapes = [...st.shapes.filter((s: any) => !s.from3d), ...made];
  for (const s of st.shapes) if (sketch.has(s.id)) s.noMill = true;
  st.selectedShapeIds = made.map(s => s.id);
  const thick = Number(getStock().thick) || 0;
  log(t("body.millDone", { n: made.length, h: +plan.height.toFixed(2) }));
  if (thick > 0 && Math.abs(thick - plan.height) > 0.01) log(t("body.millThick", { h: +plan.height.toFixed(2), t: thick }));
  if (plan.inner) log(t("body.millInner", { n: plan.inner }));
  if (plan.raised) log(t("body.millRaisedOk", { n: plan.raised }));
  const chamfers = plan.ops.filter(o => o.mode === "chamfer").length;
  if (chamfers) log(t(vbit ? "body.millChamfer" : "body.millChamferNoTool", { n: chamfers, tool: vbit?.name || "" }));
  if (plan.rounds) log(t("body.millRounds", { n: plan.rounds }));
  if (plan.edgeLow) log(t("body.millEdgeLow", { n: plan.edgeLow }));
  return true;
}
