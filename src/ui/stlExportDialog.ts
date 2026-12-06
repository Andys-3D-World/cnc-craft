/**
 * STL FÜR DEN 3D-DRUCK (Extras → STL exportieren)
 *
 * Die Auswahl (ohne Auswahl: alles) wird zu einem Körper (Rechnung in view3d/solid.ts). Die Formen sind in Gruppen
 * eingeteilt – Laser: je Ebene, Fräse: je Bearbeitungsart, Plasma: eine Gruppe. Jede Gruppe ist Grundkörper
 * (Höhe), Vertiefung (Tiefe), Erhebung (Höhe) oder bleibt weg. Vorschlag: Laser-Schnitt = Grundkörper,
 * Füllen/Gravieren = Vertiefung; Fräse: außen/innen = Grundkörper, Tasche/V-Carve = Vertiefung mit der Frästiefe.
 * Live-Vorschau im 3D-Betrachter, Speichern als binäres STL über den Dialog (Pfad danach nie verändern).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { writeFile } from "@tauri-apps/plugin-fs";
import { t, keysWithPrefix } from "../i18n/i18n";
import { app } from "../editor/editorState";
import { loadRustUi } from "../rustUi";
import { selectedShapes } from "../editor/selection";
import { isClosedShape } from "../shapeTransform";
import { layerForShape } from "../laserLayers";
import { isLaser, isPlasma } from "../machineMode";
import { Viewer3D } from "../view3d/viewer3d";
import { buildSolid, shellMeshes, stlBinary, shellBounds, Shell, SolidKind, type SolidPart } from "../view3d/solid";
import { solidInRust, partsForRust } from "../view3d/solidRust";

type Kind = SolidKind | "skip";
interface Group { key: string; name: string; color: string; kind: Kind; value: number; shapes: any[] }

const KEY = "cnc_craft_stl";
const KINDS: Kind[] = ["body", "recess", "raise", "skip"];
const DEF_VALUE: Record<Kind, number> = { body: 3, recess: 0.6, raise: 1, skip: 0 };

const MILL_NAME: Record<string, string> = { "on-line": "mode.engrave", pocket: "mode.pocket", vcarve: "mode.vcarve", drill: "mode.drill" };

/** Formen in Gruppen einteilen, mit Vorschlag für die Art */
function makeGroups(shapes: any[]): Group[] {
  const map = new Map<string, Group>();
  for (const s of shapes) {
    if (!isClosedShape(s)) continue;
    let key: string, name: string, color = "#999", kind: Kind = "body", value = DEF_VALUE.body;
    if (isPlasma()) { key = "P"; name = t("stl.all"); }
    else if (isLaser()) {
      const l = layerForShape(s);
      key = "L:" + (l?.id || "-"); name = l?.name || "–"; color = l?.color || color;
      const cut = !!l && l.mode !== "fill" && l.power >= 70;
      kind = cut ? "body" : l && l.mode !== "line" ? "recess" : "skip";
      value = DEF_VALUE[kind];
    } else {
      const m = String(s.millingMode || "outside");
      // außen + innen gehören zusammen, sonst würde ein Loch zu einem eigenen Körper statt frei zu bleiben
      const cut = m === "outside" || m === "inside";
      key = "M:" + (cut ? "cut" : m); name = cut ? `${t("mode.part")} / ${t("mode.hole")}` : MILL_NAME[m] ? t(MILL_NAME[m]) : m;
      kind = cut ? "body" : m === "pocket" || m === "vcarve" || m === "drill" ? "recess" : "skip";
      value = kind === "recess" ? Math.abs(Number(s.millingDepth)) || DEF_VALUE.recess : DEF_VALUE[kind];
    }
    let g = map.get(key);
    if (!g) { g = { key, name, color, kind, value, shapes: [] }; map.set(key, g); }
    g.shapes.push(s);
  }
  // zuletzt benutzte Einstellungen je Gruppe
  let mem: Record<string, { kind: Kind; value: number }> = {};
  try { mem = JSON.parse(localStorage.getItem(KEY) || "{}").groups || {}; } catch { /* egal */ }
  for (const g of map.values()) {
    const m = mem[g.key];
    if (m && KINDS.includes(m.kind) && Number.isFinite(Number(m.value)) && Number(m.value) >= 0) { g.kind = m.kind; g.value = Number(m.value); }
  }
  return [...map.values()];
}

/** Rechnen, Anzeige-Text, Merken und Speichern – für das Fenster aus Rust */
function stlBuilder(groups: Group[], log: (s: string) => void) {
  let viewer: Viewer3D | null = null;
  let shells: Shell[] = [];
  let lastParts: SolidPart[] = [];
  let first = true;
  return {
    attach(cv: HTMLCanvasElement) { viewer = new Viewer3D(cv); },
    /** kinds/vals = Auswahl und Text je Gruppe; gibt Info-Text und Dreiecke */
    build(kinds: string[], vals: string[]) {
      groups.forEach((g, i) => {
        g.kind = kinds[i] as Kind;
        const v = parseFloat(vals[i]);
        g.value = Number.isFinite(v) && v >= 0 ? v : DEF_VALUE[g.kind];
      });
      lastParts = groups.filter(g => g.kind !== "skip").map(g => ({ kind: g.kind as SolidKind, value: g.value, shapes: g.shapes }));
      shells = buildSolid(lastParts);
      if (viewer?.ok) viewer.setMeshes(shellMeshes(shells), !first);
      first = false;
      const b = shellBounds(shells);
      const n = shells.reduce((a, s) => a + s.tris.length / 9, 0);
      const info = !viewer?.ok ? t("v3d.noGl")
        : b ? t("stl.info", { w: (b.x1 - b.x0).toFixed(1), d: (b.y1 - b.y0).toFixed(1), h: (b.z1 - b.z0).toFixed(1), n }) : t("stl.empty");
      return { info, n };
    },
    destroy() { viewer?.destroy(); },
    /** Speichern-Dialog, dann STL schreiben; done() nach Erfolg */
    async save(done: () => void) {
      if (!shells.length) return;
      // zuletzt benutzte Einstellungen je Gruppe
      let o: any = {};
      try { o = JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch { /* egal */ }
      o.groups = { ...(o.groups || {}) };
      for (const g of groups) o.groups[g.key] = { kind: g.kind, value: g.value };
      try { localStorage.setItem(KEY, JSON.stringify(o)); } catch { /* egal */ }
      try {
        const p = await save({ title: t("stl.saveTitle"), defaultPath: "cnc-craft.stl", filters: [{ name: "STL", extensions: ["stl"] }] });
        if (!p) return;
        // in the app the triangles come from Rust (solid.rs, solid_check), without Rust from the window
        const out = await solidInRust({ op: "solid", parts: partsForRust(lastParts) }, shells);
        const data = stlBinary(out);
        await writeFile(String(p), data);
        log(t("stl.saved", { n: (data.length - 84) / 50, p: String(p) }));
        done();
      } catch (e) {
        log(`${t("log.error")} ${e}`);
      }
    },
  };
}

export function openStlExport(log: (s: string) => void) {
  const sel = selectedShapes();
  const groups = makeGroups(sel.length ? sel : app().shapes);
  if (!groups.length) { log(t("stl.none")); return; }
  // das Fenster zeichnet Rust (src-ui/stl.rs); Rechnen, 3D-Vorschau und Speichern bleiben hier
  void loadRustUi().then(ui => {
    document.getElementById("stlx-dialog-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("stl.kind."), "stlx.title", "stl.kindHint", "stl.save", "dlg.close"].map(k => [k, t(k)]));
    const b = stlBuilder(groups, log);
    let attached = false;
    ui!.open_stl_export(JSON.stringify(texts), JSON.stringify({
      desc: t(sel.length ? "stl.descSel" : "stl.descAll", { n: groups.reduce((a, g) => a + g.shapes.length, 0) }),
      groups: groups.map(g => ({ name: g.name, color: g.color, n: g.shapes.length, kind: g.kind, value: String(g.value) })),
    }), {
      build: (kinds: string, vals: string) => {
        const cv = document.getElementById("stl-cv") as HTMLCanvasElement | null;
        if (!cv) return "{}";
        if (!attached) { attached = true; b.attach(cv); }
        return JSON.stringify(b.build(JSON.parse(kinds), JSON.parse(vals)));
      },
      save: (done: () => void) => b.save(done),
      close: () => b.destroy(),
    });
  });
}
