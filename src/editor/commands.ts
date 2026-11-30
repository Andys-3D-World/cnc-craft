/**
 * BEARBEITEN-BEFEHLE + TASTENKÜRZEL (wie in LightBurn)
 *
 *  Strg+Z / Strg+Y      Rückgängig / Wiederholen (auch Strg+Shift+Z)
 *  Strg+C / X / V       Kopieren / Ausschneiden / Einfügen
 *  Strg+D               Duplizieren
 *  Strg+A               Alles auswählen
 *  Strg+G / Strg+U      Gruppieren / Gruppe auflösen
 *  Strg+Shift+U         In Teile aufteilen (Kontur + Löcher = ein Teil)
 *  Entf / Rücktaste     Löschen
 *  Pfeiltasten          1 mm verschieben (Shift = 10 mm, Alt = 0,1 mm)
 *  V H L R E P A T M    Werkzeuge
 *  Strg+I               Datei importieren (SVG, DXF, PDF, STL, Bild ...)
 *  Strg+E               Zeichnung exportieren (SVG, DXF, PDF, PLT)
 *  Rechtsklick          Menü (ui/contextMenu.ts)
 *  Strg+O / Strg+S      Projekt öffnen / speichern (Strg+Shift+S = speichern unter)
 *  F                    Alles zeigen (Zoom auf Bett)
 *  Leertaste halten     Ansicht verschieben
 */
import { openShapeLibrary } from "./shapeLibrary";
import { openView3D } from "../ui/view3dDialog";
import { openStlExport } from "../ui/stlExportDialog";
import { openNodeEditor } from "../nodes/nodeEditor";
import { openStencilDialog } from "./stencilTool";
import { app, bedSizeMm, ToolName } from "./editorState";
import { undo, redo, checkpoint } from "./history";
import { openHealDialog } from "../ui/healDialog";
import { openLongBoard } from "../ui/longBoardDialog";
import { openMoulding, openRidge, openTexture } from "../ui/decoDialogs";
import { openReliefFromSelection } from "../ui/reliefDialog";
import { openKeepOutDialog } from "../ui/keepOutDialog";
import { combine, splitByLines, roundCorners, patternFill, weldAndScore, tileShapes, BoolOp, OpResult, PatternOptions, Tile } from "./shapeOps";
import { effectiveLayer, getLayers } from "../laserLayers";
import { cutForShape } from "../plasmaCuts";
import { centerOn } from "./dims";
import { toImageUV, splitImage } from "../raster/imageShape";
import { selectedShapes, selectionBounds } from "./selection";
import { setTool, onToolKey, live, updateCursor, pick } from "./tools";
import { offsetOpenPath, sideOf } from "./offsetOpen";
import { importInApp, readInRust } from "../importers/importRust";
import { opSummary, opFromSummary, opSumUsable, type OpSum, tileSummary, tilesFromSummary, tileSumUsable, type TileSum, patternFromPlan, patternPlanUsable, type PatternPlanSum, applyFillet, filletUsable, type FilletRow } from "./shapeOpsRust";
import { joinOpenSummary, path as rustPath, pts as rustPts } from "./pathOpsRust";
import { checkedPartGroups } from "./editMathRust";
import { explodePath, joinOpen } from "./joinExplode";
import { runCommand } from "./cmdLine";
import { options, saveOptions } from "./editorState";
import { openBodyDialog } from "../ui/bodyDialog";
import { initCmdLine, toggleCmdLine, openCmdLine } from "./cmdLine";
import {
  MM_TO_PIXEL, Bounds, groupBounds, translateShape, scaleShape, rotateShape, cloneShape, newId,
  shapeToPaths, isClosedShape, createPolyline, pathArea, pointInPath, convertToPolyline, updatePolylineBounds, type Pt
} from "../shapeTransform";
import { openExportMenu, initCanvasMenu } from "../ui/contextMenu";
import { offsetPolygon } from "../polyOffset";
import { openFacingDialog } from "../ui/facingDialog";
import { getMachineMode } from "../machineMode";
import { editRun, openGenerator, runInSelection } from "./genEdit";
import { openTestCardRead } from "./testCardRead";
import { openQrDialog } from "./qrTool";
import { openSerialDialog } from "./serial";
import { openThicknessDialog } from "./thickness";
import { openDogboneDialog } from "./dogbone";
import { openSplitPanel } from "../ui/splitPanel";
import { openReimport } from "../ui/reimportPanel";
import { nestShapesAsync, NestOptions, NestAnchor, NestDir, NEST_ANCHORS, nestDirAllowed } from "./nest";
import { activeBed, addBed, allBedsBounds, bedCount, bedName, bedShapes, moveToBed, switchBed } from "./beds";
import { assignPartGroups } from "./parts";
import { updateDimensionInputs } from "../uiInputs";
import { openStartPage } from "../ui/startPage";
import { importWithDialog, openProjectWithDialog, saveProject } from "../importers/importManager";
import { t } from "../i18n/i18n";
import { openFontTester } from "../ui/fontTester";
import { initEditTools, openCopiesOnPathDialog, openPerforateDialog, openArrayDialog, openCutStartDialog, openDedupeDialog, openPrintCutDialog, openShearDialog, openSimplifyDialog, openToImageDialog, reverseDirection } from "./editTools";
import { isOpenShape, shapesWithSameKey, SIZE_TOL_MM, unitsOfSameSize } from "./selectSimilar";
import { openTextOnPathDialog, initTextOnPath } from "./textOnPathTool";
import { setTrimLog } from "./trimTool";
import { distributeDeltas } from "./distribute";
import { esc } from "../setupSheet";
import { initLinks, markLinked, prepareLinkSources, selectFamily, selectOriginal, unlinkSelection } from "./linked";
import { ruleNow } from "../ruleCheckRust";

let redrawFn: () => void = () => {};
let log: (t: string) => void = () => {};
let canvasEl: HTMLCanvasElement;
let clipboard: any[] = [];
let pasteCount = 0;

const TOOL_KEYS: Record<string, ToolName> = {
  v: "select", h: "pan", l: "line", r: "rect", c: "circle", e: "ellipse", p: "polygon", a: "arc", t: "text", m: "measure",
  n: "node", b: "pen", d: "dim"
};

function done() {
  updateDimensionInputs(null);
  redrawFn();
}

// =====================================================================
// BEFEHLE
// =====================================================================

export const commands: Record<string, () => void> = {
  undo: () => { if (undo()) done(); else log(t("edit.nothingToUndo")); },
  redo: () => { if (redo()) done(); },

  copy: () => {
    const sel = selectedShapes();
    if (!sel.length) return;
    clipboard = sel.map(cloneShape);
    pasteCount = 0;
    log(t("edit.copied", { n: sel.length }));
  },
  cut: () => { commands.copy(); commands.delete(); },
  paste: () => {
    if (!clipboard.length) return;
    pasteCount++;
    insertCopies(clipboard, 5 * MM_TO_PIXEL * pasteCount);
  },
  duplicate: () => {
    const sel = selectedShapes();
    if (!sel.length) return;
    insertCopies(sel, 5 * MM_TO_PIXEL);
  },
  // Linked copies (linkedCopies.ts): copy follows its original, keeps its own place
  duplicateLinked: () => {
    const sel = selectedShapes();
    if (!sel.length) { log(t("dup.selectFirst")); return; }
    insertCopies(prepareLinkSources(sel), 5 * MM_TO_PIXEL, true);
  },
  unlink: () => { unlinkSelection(selectedShapes()); done(); },
  selectOriginal: () => { selectOriginal(selectedShapes()); done(); },
  selectLinked: () => { selectFamily(selectedShapes()); done(); },
  delete: () => {
    const st = app();
    const n = st.selectedShapeIds.length;
    if (!n) return;
    const ids = new Set(st.selectedShapeIds);
    st.shapes = st.shapes.filter((s: any) => !ids.has(s.id));
    st.selectedShapeIds = [];
    log(t("edit.deleted", { n }));
    done();
  },
  selectAll: () => {
    const st = app();
    st.selectedShapeIds = st.shapes.map((s: any) => s.id);
    done();
  },
  selectOpen: () => {
    const st = app();
    const list = st.shapes.filter(isOpenShape);
    st.selectedShapeIds = list.map((s: any) => s.id);
    log(t("selsim.open", { n: list.length }));
    done();
  },
  selectSameLayer: () => {
    const st = app(), sel = selectedShapes();
    if (!sel.length) { log(t("selsim.needOne")); return; }
    const list = shapesWithSameKey<any>(st.shapes, sel, layerKey);
    st.selectedShapeIds = list.map((s: any) => s.id);
    log(t("selsim.layer", { n: list.length }));
    done();
  },
  selectSameSize: () => {
    const st = app(), sel = selectedShapes();
    if (!sel.length) { log(t("selsim.needOne")); return; }
    const byUnit = new Map<string, any[]>();
    for (const s of st.shapes) { const k = s.groupId || s.id; if (!byUnit.has(k)) byUnit.set(k, []); byUnit.get(k)!.push(s); }
    const sizes = [...byUnit.entries()].flatMap(([key, m]) => {
      const b = groupBounds(m);
      return b ? [{ key, w: (b.maxX - b.minX) / MM_TO_PIXEL, h: (b.maxY - b.minY) / MM_TO_PIXEL }] : [];
    });
    // gleich große Teile: Rust (WebAssembly) sucht; nur bekannte Schlüssel gelten, sonst sucht das Fenster
    const refs = [...new Set(sel.map(s => s.groupId || s.id))], known = new Set(sizes.map(u => u.key));
    const keys = new Set(ruleNow(["unitsOfSameSize", sizes, refs, SIZE_TOL_MM], () => [...unitsOfSameSize(sizes, new Set(refs), SIZE_TOL_MM)],
      r => Array.isArray(r) && r.every((k: unknown) => typeof k === "string" && known.has(k))));
    st.selectedShapeIds = st.shapes.filter((s: any) => keys.has(s.groupId || s.id)).map((s: any) => s.id);
    log(t("selsim.size", { n: keys.size }));
    done();
  },
  shear: () => openShearDialog(),
  printCut: () => openPrintCutDialog(),
  toImage: () => openToImageDialog(),

  group: () => {
    const sel = selectedShapes();
    if (sel.length < 2) { log(t("edit.groupNeedTwo")); return; }
    const gid = "grp-" + newId();
    sel.forEach(s => { s.groupId = gid; });
    log(t("edit.grouped", { n: sel.length }));
    done();
  },
  keepOut: () => openKeepOutDialog(log, () => { done(); checkpoint(); }),
  heal: () => openHealDialog(log, () => { done(); checkpoint(); }),
  relief: () => openReliefFromSelection(log),
  texture: () => openTexture(log, redrawFn),
  ridge: () => openRidge(log, redrawFn),
  moulding: () => openMoulding(log),

  ungroup: () => {
    const sel = selectedShapes();
    let n = 0;
    sel.forEach(s => { if (s.groupId) { delete s.groupId; n++; } });
    if (n) log(t("edit.ungrouped", { n }));
    done();
  },
  // Reihenfolge: ganz nach vorne = zuletzt gezeichnet, ganz nach hinten = zuerst
  toFront: () => reorder(true),
  toBack: () => reorder(false),
  // Kreise, Bögen, Linien in Polylinien umwandeln (dann mit Punkte-Bearbeiten änderbar)
  toPath: () => {
    const sel = selectedShapes().filter(s => s.type !== "polyline" && s.type !== "image");
    if (!sel.length) return;
    sel.forEach(s => convertToPolyline(s));
    log(t("cm.toPathDone", { n: sel.length }));
    done();
  },

  splitParts: async () => {
    const st = app();
    const sel = selectedShapes();
    const list = sel.length ? sel : st.shapes;
    if (!list.length) return;
    const n = await checkedPartGroups(list, assignPartGroups); // in the app Rust finds the parts (editmath.rs)
    log(t("edit.splitParts", { n }));
    st.selectedShapeIds = [];
    done();
  },

  mirrorH: () => transformSelection((s, c) => scaleShape(s, c.x, c.y, -1, 1), c => ({ kind: "scale", ox: c.x, oy: c.y, sx: -1, sy: 1 })),
  mirrorV: () => transformSelection((s, c) => scaleShape(s, c.x, c.y, 1, -1), c => ({ kind: "scale", ox: c.x, oy: c.y, sx: 1, sy: -1 })),
  rotateLeft: () => transformSelection((s, c) => rotateShape(s, c.x, c.y, Math.PI / 2), c => ({ kind: "rotate", cx: c.x, cy: c.y, angle: Math.PI / 2 })),
  rotateRight: () => transformSelection((s, c) => rotateShape(s, c.x, c.y, -Math.PI / 2), c => ({ kind: "rotate", cx: c.x, cy: c.y, angle: -Math.PI / 2 })),

  alignLeft: () => align("left"),
  alignCenterH: () => align("centerH"),
  alignRight: () => align("right"),
  alignTop: () => align("top"),
  alignCenterV: () => align("centerV"),
  alignBottom: () => align("bottom"),
  distributeH: () => distribute("x"),
  distributeV: () => distribute("y"),

  offset: () => openOffsetDialog(),
  boolUnion: () => runCombine("union"),
  boolSubtract: () => runCombine("subtract"),
  boolIntersect: () => runCombine("intersect"),
  splitByLine: async () => applyOp(await checkedOp("split", selectedShapes(), splitByLines), "ops.splitDone"),
  fillet: () => openFilletDialog(),
  imageMask: () => imageMask(),
  imageSplit: () => { imageSplit(); },
  patternFill: () => openPatternDialog(),
  weldScore: () => weldScore(),
  centerFix: () => centerFix(),
  nest: () => openNestDialog(),
  boxgen: () => openGenerator("box", log, () => { done(); checkpoint(); }),
  mandala: () => openGenerator("mandala", log, () => { done(); checkpoint(); }),
  birdhouse: () => openGenerator("birdhouse", log, () => { done(); checkpoint(); }),
  ornament: () => openGenerator("ornament", log, () => { done(); checkpoint(); }),
  gear: () => openGenerator("gear", log, () => { done(); checkpoint(); }),
  hinge: () => openGenerator("hinge", log, () => { done(); checkpoint(); }),
  scale: () => openGenerator("scale", log, () => { done(); checkpoint(); }),
  joint: () => openGenerator("joint", log, () => { done(); checkpoint(); }),
  shelf: () => openGenerator("shelf", log, () => { done(); checkpoint(); }),
  divider: () => openGenerator("divider", log, () => { done(); checkpoint(); }),
  foldBox: () => openGenerator("foldBox", log, () => { done(); checkpoint(); }),
  vent: () => openGenerator("vent", log, () => { done(); checkpoint(); }),
  birth: () => openGenerator("birth", log, () => { done(); checkpoint(); }),
  letterTopper: () => openGenerator("letterTopper", log, () => { done(); checkpoint(); }),
  puzzle: () => openGenerator("puzzle", log, () => { done(); checkpoint(); }),
  wordTiles: () => openGenerator("wordTiles", log, () => { done(); checkpoint(); }),
  shadowBox: () => openGenerator("shadowBox", log, () => { done(); checkpoint(); }),
  slotOrnament: () => openGenerator("slotOrnament", log, () => { done(); checkpoint(); }),
  candyHolder: () => openGenerator("candyHolder", log, () => { done(); checkpoint(); }),
  shapeBox: () => openGenerator("shapeBox", log, () => { done(); checkpoint(); }),
  family: () => openGenerator("family", log, () => { done(); checkpoint(); }),
  // Opferplatte planen: ganzes Bett, eine Seite (Nullpunkt links unten, Z auf der Opferplatte)
  surface: () => {
    if (getMachineMode() !== "mill") { log(t("face.spoil.millOnly")); return; }
    const b = bedSizeMm(); openFacingDialog({ x0: 0, y0: 0, w: b.w, h: b.h, thick: 0, height: 0, spoil: true, bed: b }, log); },
  shapeLib: () => openShapeLibrary(log),
  nameGen: () => openGenerator("name", log, () => { done(); checkpoint(); }),
  materialTest: () => openGenerator("materialTest", log, () => { done(); checkpoint(); }),
  testCard: () => openGenerator("testCard", log, () => { done(); checkpoint(); }),
  testCardRead: () => {
    const run = runInSelection(selectedShapes());
    if (run?.type === "testCard") openTestCardRead(app().shapes.filter((s: any) => s.gen?.id === run.id), run.s, log);
  },
  qrCode: () => openQrDialog(log, () => { done(); checkpoint(); }),
  // Rechtsklick: Teile aus einem Generator nochmal mit dessen Fenster bearbeiten (QR-Code hat sein eigenes Bearbeiten)
  editGenerator: () => {
    const sel = selectedShapes(), run = runInSelection(sel), qr = sel.find(s => s.qrData);
    if (run) editRun(run, log, () => { done(); checkpoint(); });
    else if (qr) openQrDialog(log, () => { done(); checkpoint(); }, qr);
  },
  serial: () => openSerialDialog(log, () => { done(); checkpoint(); }),
  thickness: () => openThicknessDialog(log, () => { done(); checkpoint(); }),
  dogbone: () => openDogboneDialog(log, () => { done(); checkpoint(); }),
  view3d: () => openView3D(),
  stlExport: () => openStlExport(log),
  nodeGraph: () => openNodeEditor(log),
  tiles: () => openTileDialog(),
  seamSplit: () => openSplitPanel(),
  longBoard: () => openLongBoard(log),
  duplicateDialog: () => openDuplicateDialog(),
  array: () => openArrayDialog(),
  copiesOnPath: () => openCopiesOnPathDialog(),
  perforate: () => openPerforateDialog(),
  stencilBridge: () => openStencilDialog(log, redrawFn, () => { done(); checkpoint(); }),
  fontTest: () => openFontTester(log),
  label: () => openGenerator("label", log, () => { done(); checkpoint(); }),
  keychain: () => openGenerator("keychain", log, () => { done(); checkpoint(); }),
  frame: () => openGenerator("frame", log, () => { done(); checkpoint(); }),
  textOnPath: () => openTextOnPathDialog(),
  simplify: () => openSimplifyDialog(),
  dedupe: () => openDedupeDialog(),
  cutStart: () => openCutStartDialog(),
  reverseDir: () => reverseDirection(),
  importFile: () => { importWithDialog(); },
  reimport: () => openReimport(log),
  openProject: () => { openProjectWithDialog(); },
  recentProjects: () => { void openStartPage(false); },
  saveProject: () => { saveProject(false); },
  saveProjectAs: () => { saveProject(true); },
  zoomFit: () => zoomFit(),
  cmdLine: () => toggleCmdLine(),
  joinLines: () => joinLines(),
  explode: () => explodeShapes(),
  stretch: () => runCommand("stretch"),
  scaleRef: () => runCommand("scale"),
  ortho: () => toggleOrtho(),
  body3d: () => openBodyDialog(log, false, redrawFn),
  extrude: () => openBodyDialog(log, true, redrawFn),
  exportVector: () => openExportMenu(document.querySelector<HTMLElement>('[data-fly="file"] [data-fly-btn]')),

  toolSelect: () => setTool("select"),
  toolPan: () => setTool("pan"),
  toolLine: () => setTool("line"),
  toolRect: () => setTool("rect"),
  toolEllipse: () => setTool("ellipse"),
  toolPolygon: () => setTool("polygon"),
  toolArc: () => setTool("arc"),
  toolText: () => setTool("text"),
  toolMeasure: () => setTool("measure")
};

/** Kopien mit neuen IDs und eigenen Gruppen, um offsetPx nach rechts unten versetzt. linked = verknüpfte Kopien */
export function makeCopies(source: any[], offsetPx: number, linked = false): any[] {
  const groupMap = new Map<string, string>(), genMap = new Map<string, string>();
  const out = source.map(s => {
    const c = cloneShape(s);
    c.id = newId();
    delete c.ngOut; // Kopie gehört nicht mehr zum Ergebnis des Knotengraphen
    delete c.from3d; // Kopie einer Fräsform aus dem 3D-Körper: wird beim nächsten Erzeugen nicht mitgelöscht
    if (c.gen) { // Kopie eines Generator-Laufs = eigener Lauf
      if (!genMap.has(c.gen.id)) genMap.set(c.gen.id, newId());
      c.gen.id = genMap.get(c.gen.id);
    }
    if (c.groupId) {
      if (!groupMap.has(c.groupId)) groupMap.set(c.groupId, "grp-" + newId());
      c.groupId = groupMap.get(c.groupId);
    }
    translateShape(c, offsetPx, -offsetPx);
    return c;
  });
  // Bedingungen (constrainTool.ts) auf die neuen Kennungen umschreiben; was auf nicht mitkopierte Formen zeigt, fällt weg
  const idMap = new Map(source.map((s, i) => [s.id, out[i].id]));
  for (const c of out) if (c.gcons) {
    const re = (id: string) => idMap.get(id);
    c.gcons = c.gcons.filter((g: any) => Object.keys(g.ns || {}).every(id => idMap.has(id))).map((g: any) => {
      const m = JSON.parse(JSON.stringify(g));
      for (const k of ["a", "b", "c", "d", "p", "q"]) if (m[k]?.id) m[k].id = re(m[k].id);
      m.ns = Object.fromEntries(Object.entries(m.ns).map(([id, n]) => [re(id), n]));
      return m;
    });
    if (!c.gcons.length) delete c.gcons;
  }
  // Inseln einer bestimmten Tasche (Fräsformen aus dem 3D-Körper): auf die kopierte Tasche zeigen
  for (const c of out) if (Array.isArray(c.islandFor)) c.islandFor = c.islandFor.map((id: string) => idMap.get(id) ?? id);
  // 3D-Schritte (bodyDialog.ts): Profil auf die neuen Kennungen, nur wenn alle Profil-Formen mitkopiert wurden
  for (const c of out) if (c.feat3d) {
    c.feat3d = c.feat3d.filter((f: any) => f.profile.every((id: string) => idMap.has(id)))
      .map((f: any) => ({ ...f, id: "f-" + newId(), profile: f.profile.map((id: string) => idMap.get(id)) }));
    if (!c.feat3d.length) delete c.feat3d;
  }
  if (linked) markLinked(source, out);
  else for (const c of out) delete c.linkFrame; // a plain copy of an original is no original itself
  return out;
}

function insertCopies(source: any[], offsetPx: number, linked = false) {
  const st = app();
  const copies = makeCopies(source, offsetPx, linked);
  st.shapes = [...st.shapes, ...copies];
  st.selectedShapeIds = copies.map(c => c.id);
  log(linked ? t("link.made", { n: new Set(copies.map(c => c.groupId || c.id)).size }) : t("edit.pasted", { n: copies.length }));
  done();
}

/** nur einfache Daten (Zahlen, Texte, Listen, einfache Objekte) – dann kann Rusts Antwort die Form ganz ersetzen */
function plainData(v: unknown): boolean {
  if (v === null || typeof v !== "object") return typeof v !== "function" && typeof v !== "bigint" && typeof v !== "symbol" && (typeof v !== "number" || Number.isFinite(v));
  const proto = Object.getPrototypeOf(v);
  if (Array.isArray(v)) return v.every(plainData);
  return (proto === Object.prototype || proto === null) && Object.values(v).every(plainData);
}

async function transformSelection(fn: (s: any, center: { x: number; y: number }) => void, op?: (c: { x: number; y: number }) => Record<string, unknown>) {
  const b = selectionBounds();
  if (!b) return;
  const c = { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 };
  const sel = selectedShapes();
  // in der App ändert Rust die Formen (shapes.rs, shape_check) und seine Antwort ersetzt sie – nur bei einfachen Daten und
  // nicht bei sehr großen Auswahlen (Bilder, viele Punkte); sonst ändert das Fenster sie selbst
  const before = op && importInApp() && sel.every(plainData) ? JSON.stringify(sel) : "";
  if (op && before && before.length <= 5_000_000) {
    const done0 = await readInRust<any[] | null>("shape_check", { job: { kind: "transform", op: op(c), shapes: JSON.parse(before) } }, () => null,
      { usable: r => Array.isArray(r) && r.length === sel.length && r.every((n, i) => n && n.id === sel[i].id && plainData(n)) });
    if (done0) {
      sel.forEach((s, i) => { for (const k of Object.keys(s)) if (!(k in done0[i])) delete s[k]; Object.assign(s, done0[i]); });
      done();
      return;
    }
  }
  sel.forEach(s => fn(s, c));
  done();
}

/**
 * Ausrichten: Mehrere Teile (Gruppen zählen als ein Teil) an der Auswahl ausrichten.
 * Ist nur ein Teil ausgewählt, wird es am Arbeitsbereich (Bett) ausgerichtet.
 */
function align(kind: "left" | "centerH" | "right" | "top" | "centerV" | "bottom") {
  const sel = selectedShapes();
  if (!sel.length) return;

  // In Teile aufteilen
  const units = new Map<string, any[]>();
  sel.forEach(s => {
    const key = s.groupId || s.id;
    if (!units.has(key)) units.set(key, []);
    units.get(key)!.push(s);
  });

  let ref: Bounds;
  if (units.size === 1) {
    const bed = bedSizeMm();
    ref = { minX: 0, minY: 0, maxX: bed.w * MM_TO_PIXEL, maxY: bed.h * MM_TO_PIXEL };
  } else {
    ref = groupBounds(sel)!;
  }

  units.forEach(members => {
    const b = groupBounds(members)!;
    let dx = 0, dy = 0;
    if (kind === "left") dx = ref.minX - b.minX;
    if (kind === "right") dx = ref.maxX - b.maxX;
    if (kind === "centerH") dx = (ref.minX + ref.maxX) / 2 - (b.minX + b.maxX) / 2;
    if (kind === "bottom") dy = ref.minY - b.minY;
    if (kind === "top") dy = ref.maxY - b.maxY;
    if (kind === "centerV") dy = (ref.minY + ref.maxY) / 2 - (b.minY + b.maxY) / 2;
    members.forEach(s => translateShape(s, dx, dy));
  });
  done();
}

/** „Ebene“ je Maschine: Laser-Ebene, Plasma-Schnitt; an der Fräse Werkzeug + Bearbeitungsart + Tiefe */
function layerKey(s: any): string {
  const mode = getMachineMode();
  if (mode === "laser") return effectiveLayer(s)?.id ?? "";
  if (mode === "plasma") return cutForShape(s)?.id ?? "";
  return [s.toolId ?? "", s.millingMode ?? "", s.millingDepth ?? ""].join("|");
}

/** Gleichmäßig verteilen: gleiche Lücken zwischen 3 oder mehr Teilen (Gruppen zählen als ein Teil) */
async function distribute(axis: "x" | "y") {
  const units = new Map<string, any[]>();
  selectedShapes().forEach(s => {
    const key = s.groupId || s.id;
    if (!units.has(key)) units.set(key, []);
    units.get(key)!.push(s);
  });
  const list = [...units.values()];
  const items = list.map(m => {
    const b = groupBounds(m)!;
    return axis === "x" ? { min: b.minX, max: b.maxX } : { min: b.minY, max: b.maxY };
  });
  // in the app Rust works out the moves (editmath.rs, edit_math_check), without Rust the window does
  const r = await readInRust<{ deltas: number[]; gap: number } | null>("edit_math_check", { job: { op: "distribute", items } },
    () => { const x = distributeDeltas(items); return x ? { deltas: [...x.deltas], gap: x.gap } : null; },
    { usable: x => x === null || (x.deltas.length === items.length && x.deltas.every(Number.isFinite) && Number.isFinite(x.gap)) });
  if (!r) { log(t("dist.needThree")); return; }
  list.forEach((m, i) => m.forEach(s => translateShape(s, axis === "x" ? r.deltas[i] : 0, axis === "y" ? r.deltas[i] : 0)));
  log(t(r.gap < 0 ? "dist.overlap" : "dist.done", { n: list.length, gap: (r.gap / MM_TO_PIXEL).toFixed(2) }));
  done();
}

/** Ansicht so zoomen, dass Bett und alle Formen sichtbar sind */
export function zoomFit() {
  const st = app();
  const bed = bedSizeMm();
  // alle Betten zeigen (bei mehreren liegen sie nebeneinander), oben Platz für die Bett-Namen
  let b: Bounds = allBedsBounds();
  if (bedCount() > 1) b.maxY += 24 / Math.max(0.05, st.scale);
  const sb = groupBounds(st.shapes);
  if (sb) b = { minX: Math.min(b.minX, sb.minX), minY: Math.min(b.minY, sb.minY), maxX: Math.max(b.maxX, sb.maxX), maxY: Math.max(b.maxY, sb.maxY) };
  const W = canvasEl.width, H = canvasEl.height - 22;
  const margin = 40;
  const scale = Math.min((W - margin * 2) / (b.maxX - b.minX), (H - margin * 2) / (b.maxY - b.minY));
  st.scale = scale;
  const bedH = bed.h * MM_TO_PIXEL;
  // Mitte der Box in die Mitte des Canvas
  const cx = (b.minX + b.maxX) / 2, cy = (b.minY + b.maxY) / 2;
  st.offsetX = W / 2 - cx * scale;
  st.offsetY = H / 2 - (bedH - cy) * scale;
  redrawFn();
}

// =====================================================================
// VERSATZ-DIALOG (Offset): neue Kontur im Abstand um die Auswahl
// =====================================================================

/** Ortho ein/aus (F8, Befehl ORTHO, Haken in der Leiste) */
export function toggleOrtho() {
  options.ortho = !options.ortho;
  saveOptions();
  const box = document.getElementById("opt-ortho") as HTMLInputElement | null;
  if (box) box.checked = options.ortho;
  log(t(options.ortho ? "ortho.on" : "ortho.off"));
  redrawFn();
}

/** Formen-Eigenschaften (Werkzeug, Tiefe, Ebene …) behalten, Geometrie neu als Polylinie */
function asPolyline(like: any, pts: Pt[], closed: boolean): any {
  const c = cloneShape(like);
  c.id = newId();
  c.type = "polyline";
  c.points = pts.map(p => ({ ...p }));
  c.closed = closed;
  for (const k of ["midX", "midY", "bez", "tabPts", "gcons", "feat3d", "textData", "radius"]) delete c[k];
  if (c.tabMode === "manual") c.tabMode = "auto";
  if (!closed && (c.millingMode === "outside" || c.millingMode === "inside" || c.millingMode === "pocket")) c.millingMode = "on-line";
  updatePolylineBounds(c);
  return c;
}

/** Verbinden (Join): offene Linien der Auswahl, deren Enden sich treffen, werden ein Linienzug */
async function joinLines() {
  const st = app();
  const sel = selectedShapes().filter(isOpenLine);
  if (sel.length < 2) { log(t("join.select")); return; }
  const items = sel.map(s => ({ ref: s, pts: shapeToPaths(s)[0]?.pts || [] }));
  // in der App verbindet Rust (pathops.rs, op "joinOpen") und nennt die Linien mit ihrer Stelle in der Auswahl
  const sum = await readInRust<ReturnType<typeof joinOpenSummary>>("path_op_check",
    { job: { op: "joinOpen", items: items.map(i => rustPts(i.pts)), tol: 0.05 * MM_TO_PIXEL } },
    () => joinOpenSummary(sel, joinOpen(items, 0.05 * MM_TO_PIXEL)),
    { usable: r => Array.isArray(r) && r.every(c => c.from.every(i => sel[i])) });
  const chains = sum.map(c => ({ pts: c.pts, closed: c.closed, from: c.from.map(i => sel[i]) }));
  const made: any[] = [];
  let shapes = [...st.shapes], joined = 0;
  for (const ch of chains) {
    if (ch.from.length < 2) continue;
    const first = ch.from[0];
    const n = asPolyline(first, ch.pts, ch.closed);
    if (ch.closed && first.millingMode === "on-line") n.millingMode = "on-line";
    const gone = new Set(ch.from.map((s: any) => s.id));
    const at = shapes.indexOf(first);
    shapes = shapes.filter((s: any) => !gone.has(s.id));
    shapes.splice(Math.min(at, shapes.length), 0, n);
    made.push(n);
    joined += ch.from.length;
  }
  if (!made.length) { log(t("join.none")); return; }
  st.shapes = shapes;
  st.selectedShapeIds = made.map(s => s.id);
  log(t("join.done", { n: joined, m: made.length, c: made.filter(s => s.closed).length }));
  done();
}

/** Auflösen (Explode): Linienzüge der Auswahl in einzelne Strecken; Gruppen werden aufgelöst */
async function explodeShapes() {
  const st = app();
  const sel = selectedShapes();
  if (!sel.length) { log(t("explode.select")); return; }
  let pieces = 0, ungrouped = 0, skipped = 0;
  const made: any[] = [];
  const todo: { s: any; p: { pts: Pt[]; closed: boolean } }[] = [];
  for (const s of sel) {
    if (s.groupId) { delete s.groupId; ungrouped++; }
    if (s.type !== "polyline" && s.type !== "rect") continue;
    if (s.textData || (s.points?.length || 0) > 2000) { skipped++; continue; }
    const p = shapeToPaths(s)[0];
    if (!p || p.pts.length < 3) continue;
    todo.push({ s, p });
  }
  // in der App zerlegt Rust (pathops.rs, op "explode"), sonst joinExplode.ts – je Form die Strecken
  const segsList = todo.length ? await readInRust<Pt[][][]>("path_op_check", { job: { op: "explode", list: todo.map(x => rustPath(x.p)) } },
    () => todo.map(x => explodePath(x.p.pts, x.p.closed).map(sg => rustPts(sg))),
    { usable: r => Array.isArray(r) && r.length === todo.length }) : [];
  let shapes = [...st.shapes];
  todo.forEach(({ s }, k) => {
    const segs = segsList[k];
    if (segs.length < 2) return;
    const parts = segs.map(([a, b]) => asPolyline(s, [a, b], false));
    const at = shapes.indexOf(s);
    if (at < 0) return; // inzwischen gelöscht
    shapes.splice(at, 1, ...parts);
    made.push(...parts);
    pieces += parts.length;
  });
  if (!pieces && !ungrouped) { log(t(skipped ? "explode.tooMany" : "explode.none")); return; }
  st.shapes = shapes;
  if (made.length) st.selectedShapeIds = made.map(s => s.id);
  log(t("explode.done", { n: pieces, g: ungrouped }));
  done();
}

/** Offene Linien für den Versatz: offene Polylinien, Linien, Bögen */
const isOpenLine = (s: any) => !s.textData && ((s.type === "polyline" && !s.closed && s.points?.length >= 2) || s.type === "line" || s.type === "arc");

function openOffsetDialog() {
  const sel = selectedShapes().filter(isClosedShape);
  const open = selectedShapes().filter(isOpenLine);
  if (!sel.length && !open.length) { log(t("offset.selectFirst")); return; }

  document.getElementById("offset-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "offset-dialog-overlay";
  ov.style.cssText = "position:fixed;inset:0;z-index:5000;background:rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;";
  ov.innerHTML = `
    <div style="background:var(--bg-panel);border:1px solid var(--border-color);border-radius:12px;padding:18px;width:340px;color:var(--text-main);display:flex;flex-direction:column;gap:10px;font-family:var(--font-ui);">
      <h3 style="margin:0;font-size:1rem;">⧉ ${t("offset.title")}</h3>
      <label style="display:flex;justify-content:space-between;align-items:center;font-size:0.85rem;">${t("offset.distance")}
        <input id="off-dist" type="number" value="2" min="0.01" step="0.5" style="width:90px;"></label>
      <label style="display:${sel.length ? "flex" : "none"};justify-content:space-between;align-items:center;font-size:0.85rem;">${t("offset.direction")}
        <select id="off-dir" style="width:120px;">
          <option value="out">${t("offset.out")}</option>
          <option value="in">${t("offset.in")}</option>
          <option value="both">${t("offset.both")}</option>
        </select></label>
      <label style="display:${open.length ? "flex" : "none"};justify-content:space-between;align-items:center;font-size:0.85rem;">${t("offset.openLines")}
        <select id="off-side" style="width:140px;">
          <option value="pick">${t("offset.sidePick")}</option>
          <option value="both">${t("offset.sideBoth")}</option>
        </select></label>
      <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;"><input id="off-del" type="checkbox"> ${t("offset.deleteOriginal")}</label>
      <div style="display:flex;gap:8px;">
        <button id="off-cancel" class="btn-secondary" style="flex:1;">${t("dlg.cancel")}</button>
        <button id="off-ok" class="btn-primary" style="flex:2;">✔ ${t("offset.create")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") (ov.querySelector("#off-ok") as HTMLElement).click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  (ov.querySelector("#off-cancel") as HTMLElement).onclick = close;
  (ov.querySelector("#off-ok") as HTMLElement).onclick = () => {
    const dist = parseFloat((ov.querySelector("#off-dist") as HTMLInputElement).value) || 0;
    const dir = (ov.querySelector("#off-dir") as HTMLSelectElement).value;
    const del = (ov.querySelector("#off-del") as HTMLInputElement).checked;
    const side = (ov.querySelector("#off-side") as HTMLSelectElement).value;
    close();
    if (dist <= 0) return;
    if (sel.length) makeOffsets(sel, dist * MM_TO_PIXEL, dir, del);
    if (open.length) {
      if (side === "both") void makeOpenOffsets(open, dist * MM_TO_PIXEL, null, del, !!sel.length);
      else pickOffsetSide(open, dist * MM_TO_PIXEL, del, !!sel.length);
    }
  };
  setTimeout(() => (ov.querySelector("#off-dist") as HTMLInputElement).select(), 0);
}

/**
 * Versatz offener Linien: in der App rechnet Rust (offsetopen.rs, offset_open), sonst das Fenster (offsetOpen.ts).
 * at = Punkt für die Seite (geklickt), null = beide Seiten. keepSel: die eben erzeugten geschlossenen Versätze bleiben mit ausgewählt
 */
async function makeOpenOffsets(open: any[], d: number, at: Pt | null, deleteOriginal: boolean, keepSel = false) {
  const st = app();
  const gid = "offs-" + newId();
  const created: any[] = [];
  for (const s of open) {
    const pts = shapeToPaths(s)[0]?.pts;
    if (!pts || pts.length < 2) continue;
    const sides = at ? [sideOf(pts, at)] : [1, -1];
    for (const k of sides) {
      const tol = 0.01 * MM_TO_PIXEL;
      const { lines } = await readInRust<{ lines: Pt[][] }>("offset_open", { pts: pts.map(q => ({ x: q.x, y: q.y })), d: d * k, tol, at: null },
        () => ({ lines: offsetOpenPath(pts, d * k, tol) }));
      for (const line of lines) created.push(createPolyline(line, false, "on-line", { groupId: gid }));
    }
  }
  if (deleteOriginal) {
    const ids = new Set(open.map(s => s.id));
    st.shapes = st.shapes.filter((s: any) => !ids.has(s.id));
  }
  st.shapes = [...st.shapes, ...created];
  st.selectedShapeIds = [...(keepSel ? st.selectedShapeIds : []), ...created.map(c => c.id)];
  log(created.length ? t("offset.created", { n: created.length }) : t("offset.openNone"));
  done();
}

/** Offene Linien: Seite mit der Maus wählen – Vorschau gelb gestrichelt, Klick erzeugt, Esc bricht ab */
function pickOffsetSide(open: any[], d: number, deleteOriginal: boolean, keepSel: boolean) {
  const paths = open.map(s => shapeToPaths(s)[0]?.pts).filter((p): p is Pt[] => !!p && p.length >= 2);
  const clear = () => { pick.hook = null; pick.move = null; pick.cancel = null; pick.lines = null; };
  log(t("offset.pickSide"));
  pick.from = null;
  pick.move = p => { pick.lines = paths.flatMap(pts => offsetOpenPath(pts, d * sideOf(pts, p), 0.02 * MM_TO_PIXEL)); };
  pick.hook = async p => { clear(); await makeOpenOffsets(open, d, p, deleteOriginal, keepSel); checkpoint(); };
  pick.cancel = clear;
  redrawFn();
}

/**
 * Löcher werden "andersherum" versetzt: Nach außen = Teil wird größer, also Löcher kleiner.
 */
function makeOffsets(sel: any[], d: number, dir: string, deleteOriginal: boolean) {
  const st = app();
  const paths = sel.map(s => shapeToPaths(s)[0]).filter(p => p && p.closed && p.pts.length >= 3);
  const areas = paths.map(p => Math.abs(pathArea(p.pts)));
  const created: any[] = [];
  const gid = "offs-" + newId();

  paths.forEach((p, i) => {
    let depth = 0;
    paths.forEach((q, j) => { if (j !== i && areas[j] > areas[i] && pointInPath(p.pts[0].x, p.pts[0].y, q.pts)) depth++; });
    const sign = depth % 2 === 1 ? -1 : 1;
    const dists = dir === "both" ? [d, -d] : dir === "in" ? [-d] : [d];
    dists.forEach(dd => {
      for (const loop of offsetPolygon(p.pts, dd * sign, 0.02)) {
        created.push(createPolyline(loop, true, depth % 2 === 1 ? "inside" : "outside", { groupId: gid }));
      }
    });
  });

  if (deleteOriginal) {
    const ids = new Set(sel.map(s => s.id));
    st.shapes = st.shapes.filter((s: any) => !ids.has(s.id));
  }
  st.shapes = [...st.shapes, ...created];
  st.selectedShapeIds = created.map(c => c.id);
  log(created.length ? t("offset.created", { n: created.length }) : t("offset.none"));
  done();
}

// =====================================================================
// VERSCHACHTELN-DIALOG: Teile eng aufs Bett legen (Abstand einstellbar)
// =====================================================================

const NEST_KEY = "cnc_craft_nest";
const NEST_DIRS: NestDir[] = ["left", "up", "down", "right"];
const NEST_ARROW: Record<NestDir, string> = { left: "←", up: "↑", down: "↓", right: "→" };

function loadNestOptions(): NestOptions {
  const def: NestOptions = { gapMm: 3, marginMm: 3, rotate: "90", holes: false, anchor: "bl", dir: "right" };
  try {
    const s = JSON.parse(localStorage.getItem(NEST_KEY) || "{}");
    const num = (v: any, d: number) => (Number.isFinite(Number(v)) && Number(v) >= 0 ? Number(v) : d);
    return {
      gapMm: num(s.gapMm, def.gapMm),
      marginMm: num(s.marginMm, def.marginMm),
      rotate: ["none", "90", "45", "auto"].includes(s.rotate) ? s.rotate : def.rotate,
      holes: !!s.holes,
      anchor: NEST_ANCHORS.includes(s.anchor) ? s.anchor : def.anchor,
      dir: NEST_DIRS.includes(s.dir) ? s.dir : def.dir
    };
  } catch { return def; }
}

function overflowPref(): boolean {
  try { return JSON.parse(localStorage.getItem(NEST_KEY) || "{}").overflow === true; } catch { return false; }
}

/**
 * Was nicht aufs aktive Bett gepasst hat, kommt aufs nächste Bett (gibt es keins, wird eins angelegt) und wird
 * dort verschachtelt – so lange, bis alles liegt. Passt ein Teil nicht mal auf ein leeres Bett, ist es zu groß.
 */
async function spillToBeds(opts: NestOptions, failedIds: string[], placedHere: number) {
  const start = activeBed();
  const used = [`${bedName(start)} (${placedHere})`];
  let left = failedIds;
  for (let guard = 0; left.length && guard < 100; guard++) {
    const target = activeBed() + 1 < bedCount() ? activeBed() + 1 : addBed();
    const wasEmpty = bedShapes(target).length === 0;
    const ids = new Set(left);
    moveToBed(left, target);
    switchBed(target);
    const r = await nestShapesAsync(opts, app().shapes.filter((s: any) => ids.has(s.id)));
    if (r.placed) used.push(`${bedName(target)} (${r.placed})`);
    if (!r.placed && wasEmpty) { log(t("nest.tooBig", { n: r.failed, name: bedName() })); break; }
    left = r.failedIds;
  }
  switchBed(start);
  zoomFit();
  log(t("nest.spread", { list: used.join(", ") }));
}

/**
 * Umrandung fürs Verschachteln in einer eigenen Kontur: die größte ausgewählte geschlossene Form –
 * aber nur, wenn außer ihr (und ihrer Gruppe) noch etwas anderes ausgewählt ist
 */
function nestContainer(): any | null {
  const sel = selectedShapes();
  let best: any = null, bestA = 0;
  for (const s of sel) {
    const p = shapeToPaths(s).find(q => q.closed && q.pts.length >= 3);
    if (!p) continue;
    const a = Math.abs(pathArea(p.pts));
    if (a > bestA) { bestA = a; best = s; }
  }
  if (!best) return null;
  const others = sel.filter((s: any) => s !== best && !(best.groupId && s.groupId === best.groupId));
  return others.length ? best : null;
}

function openNestDialog() {
  const st = app();
  if (!st.shapes.length) { log(t("nest.empty")); return; }
  const o = loadNestOptions();
  const n = st.selectedShapeIds.length;
  const container = nestContainer();

  document.getElementById("nest-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "nest-dialog-overlay";
  ov.style.cssText = "position:fixed;inset:0;z-index:5000;background:rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;";
  const row = "display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:0.85rem;";
  ov.innerHTML = `
    <div style="background:var(--bg-panel);border:1px solid var(--border-color);border-radius:12px;padding:18px;width:360px;color:var(--text-main);display:flex;flex-direction:column;gap:10px;font-family:var(--font-ui);">
      <h3 style="margin:0;font-size:1rem;">▦ ${t("nest.title")}</h3>
      <div style="font-size:0.8rem;color:var(--text-muted);">${n ? t("nest.scopeSel", { n }) : t("nest.scopeAll")}</div>
      <label style="${row}">${t("nest.gap")}
        <input id="nest-gap" type="number" value="${o.gapMm}" min="0" step="0.5" style="width:90px;"></label>
      <label style="${row}">${t("nest.margin")}
        <input id="nest-margin" type="number" value="${o.marginMm}" min="0" step="0.5" style="width:90px;"></label>
      <label style="${row}">${t("nest.rotate")}
        <select id="nest-rot" style="width:150px;">
          <option value="none">${t("nest.rotNone")}</option>
          <option value="90">90°</option>
          <option value="45">45°</option>
          <option value="auto">${t("nest.rotAuto")}</option>
        </select></label>
      <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;"><input id="nest-holes" type="checkbox" ${o.holes ? "checked" : ""}> ${t("nest.holes")}</label>
      <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;" title="${t("nest.overflowTip")}"><input id="nest-overflow" type="checkbox" ${overflowPref() ? "checked" : ""}> ${t("nest.overflow")}</label>
      ${container ? `<label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;" title="${t("nest.insideTip")}"><input id="nest-inside" type="checkbox" checked> ${t("nest.inside")}</label>` : ""}
      <div style="display:flex;justify-content:space-between;gap:12px;font-size:0.85rem;">
        <div style="display:flex;flex-direction:column;gap:6px;">${t("nest.start")}
          <div style="display:grid;grid-template-columns:repeat(3,28px);gap:4px;padding:5px;border:1px dashed var(--border-color);border-radius:6px;width:max-content;">
            ${NEST_ANCHORS.map(a => `<button type="button" class="nest-pick" data-anchor="${a}" title="${t("nest.a." + a)}" aria-label="${t("nest.a." + a)}">●</button>`).join("")}
          </div></div>
        <div style="display:flex;flex-direction:column;gap:6px;">${t("nest.dir")}
          <div style="display:grid;grid-template-columns:repeat(3,28px);grid-template-rows:repeat(2,28px);gap:4px;">
            <span></span><button type="button" class="nest-pick" data-dir="up" title="${t("nest.d.up")}" aria-label="${t("nest.d.up")}">${NEST_ARROW.up}</button><span></span>
            <button type="button" class="nest-pick" data-dir="left" title="${t("nest.d.left")}" aria-label="${t("nest.d.left")}">${NEST_ARROW.left}</button>
            <button type="button" class="nest-pick" data-dir="down" title="${t("nest.d.down")}" aria-label="${t("nest.d.down")}">${NEST_ARROW.down}</button>
            <button type="button" class="nest-pick" data-dir="right" title="${t("nest.d.right")}" aria-label="${t("nest.d.right")}">${NEST_ARROW.right}</button>
          </div></div>
      </div>
      <div class="only-mill" style="font-size:0.78rem;color:var(--text-muted);">${t("nest.millHint")}</div>
      <div style="display:flex;gap:8px;">
        <button id="nest-cancel" class="btn-secondary" style="flex:1;">${t("dlg.cancel")}</button>
        <button id="nest-ok" class="btn-primary" style="flex:2;">✔ ${t("nest.run")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  (ov.querySelector("#nest-rot") as HTMLSelectElement).value = o.rotate;
  // Startpunkt + Richtung: gewählter Knopf leuchtet, Pfeile in die Wand sind gesperrt
  let anchor: NestAnchor = o.anchor, dir: NestDir = o.dir;
  const paint = () => {
    if (!nestDirAllowed(anchor, dir)) dir = NEST_DIRS.find(d => nestDirAllowed(anchor, d) && (d === "right" || d === "left"))!;
    ov.querySelectorAll<HTMLButtonElement>(".nest-pick").forEach(b => {
      const on = b.dataset.anchor ? b.dataset.anchor === anchor : b.dataset.dir === dir;
      b.disabled = !!b.dataset.dir && !nestDirAllowed(anchor, b.dataset.dir as NestDir);
      b.style.cssText = `width:28px;height:28px;padding:0;border-radius:5px;cursor:pointer;font-size:${b.dataset.anchor ? "0.6rem" : "0.95rem"};`
        + `border:1px solid ${on ? "var(--accent-color)" : "var(--border-color)"};background:${on ? "var(--accent-color)" : "transparent"};`
        + `color:${on ? "#fff" : "var(--text-muted)"};opacity:${b.disabled ? 0.25 : 1};`;
    });
  };
  ov.querySelectorAll<HTMLButtonElement>(".nest-pick").forEach(b => b.addEventListener("click", () => {
    if (b.dataset.anchor) anchor = b.dataset.anchor as NestAnchor; else dir = b.dataset.dir as NestDir;
    paint();
  }));
  paint();
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") (ov.querySelector("#nest-ok") as HTMLElement).click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  (ov.querySelector("#nest-cancel") as HTMLElement).onclick = close;
  (ov.querySelector("#nest-ok") as HTMLElement).onclick = async () => {
    const num = (id: string) => Math.max(0, parseFloat((ov.querySelector(id) as HTMLInputElement).value) || 0);
    const opts: NestOptions = {
      gapMm: num("#nest-gap"),
      marginMm: num("#nest-margin"),
      rotate: (ov.querySelector("#nest-rot") as HTMLSelectElement).value as NestOptions["rotate"],
      holes: (ov.querySelector("#nest-holes") as HTMLInputElement).checked,
      anchor, dir
    };
    const overflow = (ov.querySelector("#nest-overflow") as HTMLInputElement).checked;
    try { localStorage.setItem(NEST_KEY, JSON.stringify({ ...opts, overflow })); } catch { /* egal */ }
    close();
    // In eigener Kontur: die größte ausgewählte geschlossene Form ist die Umrandung, der Rest wird hineingelegt
    const inside = container && (ov.querySelector("#nest-inside") as HTMLInputElement | null)?.checked;
    if (inside) {
      const keep = new Set(st.shapes.filter((s: any) => s === container || (container.groupId && s.groupId === container.groupId)));
      const parts = selectedShapes().filter((s: any) => !keep.has(s));
      const r = await nestShapesAsync({ ...opts, container }, parts);
      if (!r.total) log(t("nest.empty"));
      else if (r.failed) log(t("nest.insidePartial", { n: r.placed, total: r.total, failed: r.failed }));
      else log(t("nest.insideDone", { n: r.placed }));
      done();
      checkpoint();
      return;
    }
    const r = await nestShapesAsync(opts);
    if (!r.total) log(t("nest.empty"));
    else if (r.failed && overflow) { checkpoint(); await spillToBeds(opts, r.failedIds, r.placed); }
    else if (r.failed) log(t("nest.partial", { n: r.placed, total: r.total, failed: r.failed }));
    else log(t("nest.done", { n: r.placed }));
    done();
    checkpoint();
  };
  setTimeout(() => (ov.querySelector("#nest-gap") as HTMLInputElement).select(), 0);
}

// =====================================================================
// FORMEN KOMBINIEREN / ZERSCHNEIDEN / ECKEN ABRUNDEN (Rechnung in shapeOps.ts)
// =====================================================================

async function runCombine(op: BoolOp) {
  const sel = selectedShapes();
  if (sel.length < 2) { log(t("ops.needTwo")); return; }
  applyOp(await checkedOp(op, sel, shapes => combine(op, shapes)), "ops." + op + "Done");
}

/**
 * Kombinieren/Zerschneiden/Verbinden: in der App rechnet Rust (shapeops.rs, shape_ops_check), sonst das Fenster (run).
 * Beide geben dieselbe Zusammenfassung, aus der die neuen Formen gebaut werden (opFromSummary in shapeOpsRust.ts).
 */
async function checkedOp(op: BoolOp | "split" | "weld", sel: any[], run: (shapes: any[]) => OpResult, more: Record<string, unknown> = {}): Promise<OpResult> {
  const job = importInApp() ? { op, shapes: forRust(sel), ...structuredClone(more) } : {};
  const sum = await readInRust<OpSum>("shape_ops_check", { job }, () => opSummary(run(sel)) as OpSum, { usable: r => opSumUsable(r, sel) });
  return opFromSummary(sum, sel);
}

/** Auswahl für Rust: Bilder nur mit Kennung, Gruppe und Maßen (die Bilddaten braucht der Zwilling nicht) */
function forRust(sel: any[]): any[] {
  return sel.map((s: any) => s.type === "image" ? { id: s.id, type: s.type, groupId: s.groupId, x: s.x, y: s.y, w: s.w, h: s.h } : structuredClone(s));
}

/** Ergebnis übernehmen: alte Formen raus, neue rein und auswählen */
function applyOp(r: OpResult, doneKey: string) {
  if (r.error) { log(t(r.error)); return; }
  const st = app();
  const gone = new Set(r.remove);
  st.shapes = [...st.shapes.filter((s: any) => !gone.has(s)), ...r.add];
  st.selectedShapeIds = r.add.map((s: any) => s.id);
  log(t(doneKey, { n: r.remove.length, m: r.add.length }));
  done();
  checkpoint();
}

/**
 * Bildmaske: ein Bild + geschlossene Kontur(en) auswählen → das Bild wird nur innerhalb graviert.
 * Die Kontur bleibt stehen (zum Ausschneiden). Nur das Bild ausgewählt → Maske wieder weg.
 */
function imageMask() {
  const sel = selectedShapes();
  const imgs = sel.filter((s: any) => s.type === "image");
  if (imgs.length !== 1) { log(t("mask.selectOne")); return; }
  const im = imgs[0];
  const rings = sel.filter((s: any) => s !== im).flatMap((s: any) => shapeToPaths(s).filter(p => p.closed && p.pts.length >= 3).map(p => p.pts));
  if (!rings.length) {
    if (im.img?.mask) { delete im.img.mask; log(t("mask.removed")); done(); checkpoint(); }
    else log(t("mask.needContour"));
    return;
  }
  im.img = { ...im.img, mask: rings.map(r => r.map(q => toImageUV(im, q))) };
  app().selectedShapeIds = [im.id];
  log(t("mask.done", { n: rings.length }));
  done();
  checkpoint();
}

/** Bild teilen: Bild + gerade Linien auswählen; fast senkrechte Linien teilen links/rechts, fast waagerechte oben/unten */
async function imageSplit() {
  const sel = selectedShapes();
  const imgs = sel.filter((s: any) => s.type === "image");
  if (imgs.length !== 1) { log(t("isplit.select")); return; }
  const im = imgs[0];
  const lines = sel.filter((s: any) => s !== im && shapeToPaths(s).some(p => !p.closed && p.pts.length >= 2));
  if (!lines.length) { log(t("isplit.needLine")); return; }
  const cu: number[] = [], cv: number[] = [];
  for (const l of lines) {
    const p = shapeToPaths(l).find(q => !q.closed)!.pts;
    const a = toImageUV(im, p[0]), b = toImageUV(im, p[p.length - 1]);
    if (Math.abs(b.u - a.u) < Math.abs(b.v - a.v)) cu.push((a.u + b.u) / 2); else cv.push((a.v + b.v) / 2);
  }
  const pieces = await splitImage(im, cu, cv);
  if (pieces.length < 2) { log(t("isplit.outside")); return; }
  const st = app();
  const gone = new Set([im, ...lines]);
  st.shapes = [...st.shapes.filter((s: any) => !gone.has(s)), ...pieces];
  st.selectedShapeIds = pieces.map(p => p.id);
  log(t("isplit.done", { n: pieces.length }));
  done();
  checkpoint();
}

/** Verbinden und Anritzen: Ritzlinien kommen in die schwächste Linien-Ebene (Laser) bzw. werden flach graviert (Fräse) */
async function weldScore() {
  const sel = selectedShapes();
  const mark = getLayers().filter(l => l.mode === "line").sort((a, b) => a.power - b.power)[0];
  const extra = { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3 };
  const r = await checkedOp("weld", sel, shapes => weldAndScore(shapes, extra), { scoreExtra: extra });
  if (r.error) { log(t(r.error)); return; }
  applyOp(r, "weld.done");
  log(t("weld.scores", { n: r.scores || 0 }));
}

/** Mittig fixieren: die größte ausgewählte geschlossene Form ist der Bezug, alle anderen bleiben darauf mittig */
function centerFix() {
  const sel = selectedShapes();
  let ref: any = null, best = 0;
  for (const s of sel) {
    const p = shapeToPaths(s).find(q => q.closed && q.pts.length >= 3);
    const a = p ? Math.abs(pathArea(p.pts)) : 0;
    if (a > best) { best = a; ref = s; }
  }
  const n = ref ? centerOn(ref, sel) : 0;
  if (!n) { log(t("dims.needTwo")); return; }
  log(t("dims.centered", { n }));
  done();
  checkpoint();
}

// =====================================================================
// KACHELN: großes Motiv in bettgroße Stücke teilen (jede Kachel auf ein eigenes Bett)
// =====================================================================

const TILE_KEY = "cnc_craft_tiles";
interface TileOptions { w: number; h: number; beds: boolean; marks: boolean }

function openTileDialog() {
  const sel = selectedShapes();
  if (!sel.length) { log(t("tile.select")); return; }
  const bed = bedSizeMm();
  let o: TileOptions = { w: bed.w, h: bed.h, beds: true, marks: true };
  try { o = { ...o, ...JSON.parse(localStorage.getItem(TILE_KEY) || "{}") }; } catch { /* egal */ }
  const sb = groupBounds(sel)!;
  const sw = (sb.maxX - sb.minX) / MM_TO_PIXEL, sh = (sb.maxY - sb.minY) / MM_TO_PIXEL;
  document.getElementById("tile-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "tile-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:380px;">
      <h3>🧩 ${t("tile.title")}</h3>
      <div class="dlg-hint">${t("tile.desc", { w: sw.toFixed(1), h: sh.toFixed(1) })}</div>
      <label class="prop-row">${t("tile.w")}<input id="tile-w" type="number" step="1" min="5" class="prop-input" style="width:90px;"></label>
      <label class="prop-row">${t("tile.h")}<input id="tile-h" type="number" step="1" min="5" class="prop-input" style="width:90px;"></label>
      <button type="button" id="tile-bed" class="btn-secondary btn-compact">${t("tile.useBed", { w: bed.w, h: bed.h })}</button>
      <label class="prop-row" style="cursor:pointer;"><span>${t("tile.beds")}</span><input id="tile-beds" type="checkbox" style="width:auto;"></label>
      <label class="prop-row" style="cursor:pointer;"><span>${t("tile.marks")}</span><input id="tile-marks" type="checkbox" style="width:auto;"></label>
      <div class="tool-info" id="tile-info"></div>
      <div class="dlg-buttons">
        <button id="tile-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="tile-ok" class="btn-primary">✔ ${t("tile.run")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = (id: string) => ov.querySelector("#" + id) as HTMLInputElement;
  $("tile-w").value = String(o.w); $("tile-h").value = String(o.h); $("tile-beds").checked = o.beds; $("tile-marks").checked = o.marks;
  const read = (): TileOptions => ({ w: Math.max(5, parseFloat($("tile-w").value) || bed.w), h: Math.max(5, parseFloat($("tile-h").value) || bed.h), beds: $("tile-beds").checked, marks: $("tile-marks").checked });
  const info = () => { const r = read(); const c = Math.max(1, Math.ceil(sw / r.w - 1e-6)), n = Math.max(1, Math.ceil(sh / r.h - 1e-6)); $("tile-info").textContent = t("tile.info", { c, r: n, n: c * n }); };
  ov.querySelectorAll("input").forEach(i => i.addEventListener("input", info));
  $("tile-bed").onclick = () => { $("tile-w").value = String(bed.w); $("tile-h").value = String(bed.h); info(); };
  info();
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") $("tile-ok").click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $("tile-cancel").onclick = close;
  $("tile-ok").onclick = () => {
    const opts = read();
    try { localStorage.setItem(TILE_KEY, JSON.stringify(opts)); } catch { /* egal */ }
    close();
    runTiles(sel, opts);
  };
}

async function runTiles(sel: any[], o: TileOptions) {
  const W = o.w * MM_TO_PIXEL, H = o.h * MM_TO_PIXEL;
  // in der App teilt Rust (shapeops.rs), sonst das Fenster; beide geben dieselbe Zusammenfassung – bevor die Bilder dazukommen
  const job = importInApp() ? { op: "tiles", shapes: forRust(sel), w: W, h: H } : {};
  const sum = await readInRust<TileSum>("shape_ops_check", { job }, () => tileSummary(tileShapes(sel, W, H), sel) as TileSum, { usable: x => tileSumUsable(x, sel) });
  const r = tilesFromSummary(sum, sel);
  if (r.error) { log(t(r.error)); return; }
  const tiles = r.tiles;
  const tileAt = (x: number, y: number): Tile | undefined =>
    tiles.find(tl => x >= tl.x0 - 1e-6 && x <= tl.x1 + 1e-6 && y >= tl.y0 - 1e-6 && y <= tl.y1 + 1e-6);
  // Bilder an den Kachelgrenzen teilen (nur nicht gedrehte; gedrehte bleiben ganz in der Kachel ihrer Mitte)
  for (const im of sel.filter((s: any) => s.type === "image")) {
    const [p0, p1, , p3] = im.points;
    const straight = Math.abs(p1.y - p0.y) < 1e-6 && Math.abs(p3.x - p0.x) < 1e-6;
    let pieces: any[] = [cloneShape(im)];
    if (straight) {
      const xs = [...new Set(tiles.map(tl => tl.x0))], ys = [...new Set(tiles.map(tl => tl.y0))];
      const cu = xs.map(x => toImageUV(im, { x, y: p0.y }).u), cv = ys.map(y => toImageUV(im, { x: p0.x, y }).v);
      pieces = await splitImage(im, cu, cv);
    } else log(t("tile.imageRotated"));
    for (const pc of pieces) {
      const cx = pc.points.reduce((a: number, q: any) => a + q.x, 0) / 4, cy = pc.points.reduce((a: number, q: any) => a + q.y, 0) / 4;
      (tileAt(cx, cy) || tiles[0]).shapes.push(pc);
    }
  }
  const used = tiles.filter(tl => tl.shapes.length);
  if (!used.length) { log(t("tile.select")); return; }
  // Passermarken: kleine Winkel in den Kachel-Ecken (schwächste Linien-Ebene bzw. flach graviert)
  if (o.marks && tiles.length > 1) {
    const mark = getLayers().filter(l => l.mode === "line").sort((a, b) => a.power - b.power)[0];
    const extra = { ...(mark ? { laserLayerId: mark.id } : {}), millingDepth: -0.3 };
    const L = 4 * MM_TO_PIXEL;
    for (const tl of used) {
      for (const [x, y, sx, sy] of [[tl.x0, tl.y0, 1, 1], [tl.x1, tl.y0, -1, 1], [tl.x1, tl.y1, -1, -1], [tl.x0, tl.y1, 1, -1]]) {
        tl.shapes.push(createPolyline([{ x: x + sx * L, y }, { x, y }, { x, y: y + sy * L }], false, "on-line", { ...extra }));
      }
    }
  }
  const st = app();
  const gone = new Set(sel.flatMap((s: any) => s.groupId ? st.shapes.filter((q: any) => q.groupId === s.groupId) : [s]));
  st.shapes = st.shapes.filter((s: any) => !gone.has(s));
  st.selectedShapeIds = [];
  if (o.beds && used.length > 1) {
    // jede Kachel an den Nullpunkt, Kachel 1 bleibt auf diesem Bett, die anderen bekommen je ein neues Bett
    used.forEach((tl, i) => {
      tl.shapes.forEach(s => translateShape(s, -tl.x0, -tl.y0));
      st.shapes = [...st.shapes, ...tl.shapes];
      if (i > 0) moveToBed(tl.shapes.map(s => s.id), addBed());
    });
    log(t("tile.doneBeds", { n: used.length }));
    zoomFit();
  } else {
    // auf demselben Bett etwas auseinanderziehen, damit man die Kacheln sieht
    const gap = 8 * MM_TO_PIXEL;
    for (const tl of used) {
      tl.shapes.forEach(s => translateShape(s, tl.col * gap, tl.row * gap));
      st.shapes = [...st.shapes, ...tl.shapes];
    }
    st.selectedShapeIds = used.flatMap(tl => tl.shapes.map(s => s.id));
    log(t("tile.done", { n: used.length }));
  }
  done();
  checkpoint();
}

const PATTERN_KEY = "cnc_craft_pattern";

function openPatternDialog() {
  const sel = selectedShapes();
  if (sel.length < 2) { log(t("pat.select")); return; }
  let o: PatternOptions = { gapX: 3, gapY: 3, brick: false, clip: false };
  try { o = { ...o, ...JSON.parse(localStorage.getItem(PATTERN_KEY) || "{}") }; } catch { /* egal */ }
  document.getElementById("pattern-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "pattern-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:360px;">
      <h3>▦ ${t("pat.title")}</h3>
      <div class="dlg-hint">${t("pat.desc")}</div>
      <label class="prop-row">${t("pat.gapX")}<input id="pat-gx" type="number" step="0.5" min="0" class="prop-input" style="width:90px;"></label>
      <label class="prop-row">${t("pat.gapY")}<input id="pat-gy" type="number" step="0.5" min="0" class="prop-input" style="width:90px;"></label>
      <label class="prop-row" style="cursor:pointer;"><span>${t("pat.brick")}</span><input id="pat-brick" type="checkbox" style="width:auto;"></label>
      <label class="prop-row" style="cursor:pointer;"><span>${t("pat.clip")}</span><input id="pat-clip" type="checkbox" style="width:auto;"></label>
      <div class="dlg-buttons">
        <button id="pat-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="pat-ok" class="btn-primary">✔ ${t("pat.run")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = (id: string) => ov.querySelector("#" + id) as HTMLInputElement;
  $("pat-gx").value = String(o.gapX); $("pat-gy").value = String(o.gapY); $("pat-brick").checked = o.brick; $("pat-clip").checked = o.clip;
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") $("pat-ok").click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $("pat-cancel").onclick = close;
  $("pat-ok").onclick = async () => {
    const num = (id: string) => Math.max(0, parseFloat($(id).value) || 0);
    const opts: PatternOptions = { gapX: num("pat-gx"), gapY: num("pat-gy"), brick: $("pat-brick").checked, clip: $("pat-clip").checked };
    try { localStorage.setItem(PATTERN_KEY, JSON.stringify(opts)); } catch { /* egal */ }
    close();
    // in der App plant Rust (shapeops.rs, plan) und das Fenster baut die Kopien danach; ohne Rust füllt das Fenster selbst
    const job = importInApp() ? { op: "pattern", shapes: forRust(sel), o: opts, plan: true } : {};
    const plan = await readInRust<PatternPlanSum | null>("shape_ops_check", { job }, () => null, { usable: x => !!x && patternPlanUsable(x, sel) });
    const r = plan ? patternFromPlan(plan, sel) : patternFill(sel, opts);
    if (r.error) { log(t(r.error)); return; }
    const st = app();
    st.shapes = [...st.shapes, ...r.add];
    st.selectedShapeIds = r.add.map((s: any) => s.id);
    log(t("pat.done", { n: new Set(r.add.map((s: any) => s.groupId || s.id)).size }));
    done();
    checkpoint();
  };
  setTimeout(() => $("pat-gx").select(), 0);
}

const FILLET_KEY = "cnc_craft_fillet";

function openFilletDialog() {
  const sel = selectedShapes().filter((s: any) => s.type === "rect" || (s.type === "polyline" && s.closed));
  if (!sel.length) { log(t("ops.filletSelect")); return; }
  let o = { r: 3, chamfer: false };
  try { o = { ...o, ...JSON.parse(localStorage.getItem(FILLET_KEY) || "{}") }; } catch { /* egal */ }
  document.getElementById("fillet-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "fillet-dialog-overlay";
  ov.className = "dlg-overlay";
  ov.innerHTML = `
    <div class="dlg-box" role="dialog" style="width:340px;">
      <h3>◜ ${t("ops.filletTitle")}</h3>
      <div class="dlg-hint">${t("ops.filletDesc", { n: sel.length })}</div>
      <label class="prop-row">${t("ops.filletKind")}
        <select id="fil-kind" class="prop-input" style="width:auto;">
          <option value="round">${t("ops.filletRound")}</option><option value="chamfer">${t("ops.filletChamfer")}</option>
        </select></label>
      <label class="prop-row">${t("ops.filletRadius")}
        <input id="fil-r" type="number" min="0.1" step="0.5" class="prop-input" style="width:90px;"></label>
      <div class="dlg-buttons">
        <button id="fil-cancel" class="btn-secondary">${t("dlg.cancel")}</button>
        <button id="fil-ok" class="btn-primary">✔ ${t("ops.filletApply")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const rIn = ov.querySelector("#fil-r") as HTMLInputElement, kind = ov.querySelector("#fil-kind") as HTMLSelectElement;
  rIn.value = String(o.r); kind.value = o.chamfer ? "chamfer" : "round";
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") (ov.querySelector("#fil-ok") as HTMLElement).click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  (ov.querySelector("#fil-cancel") as HTMLElement).onclick = close;
  (ov.querySelector("#fil-ok") as HTMLElement).onclick = async () => {
    const r = parseFloat(rIn.value), chamfer = kind.value === "chamfer";
    close();
    if (!(r > 0)) return;
    try { localStorage.setItem(FILLET_KEY, JSON.stringify({ r, chamfer })); } catch { /* egal */ }
    // in der App rundet Rust eine Kopie ab (shapeops.rs) und die Formen übernehmen sein Ergebnis; ohne Rust rundet das Fenster
    const job = importInApp() ? { op: "fillet", shapes: forRust(sel), r: r * MM_TO_PIXEL, chamfer } : {};
    const rows = await readInRust<FilletRow[] | null>("shape_ops_check", { job }, () => null, { usable: x => !!x && filletUsable(x, sel) });
    const counts = rows ? applyFillet(rows, sel) : sel.map((s: any) => roundCorners(s, r * MM_TO_PIXEL, chamfer));
    const corners = counts.reduce((a: number, b: number) => a + b, 0);
    log(corners ? t("ops.filletDone", { n: corners, r }) : t("ops.filletNone"));
    done();
    checkpoint();
  };
  setTimeout(() => rIn.select(), 0);
}

// =====================================================================
// DUPLIZIEREN-DIALOG: Anzahl Kopien oder Bett voll, auf Wunsch gleich verschachtelt
// =====================================================================

/** Fläche, die ein Satz der Auswahl mindestens belegt (Löcher abgezogen, plus etwas Abstand) – zum Schätzen */
function occupiedArea(sel: any[], gapPx: number): number {
  const paths = sel.flatMap(s => shapeToPaths(s));
  const closed = paths.filter(p => p.closed && p.pts.length >= 3);
  let area = 0, perim = 0;
  closed.forEach((p, i) => {
    const depth = closed.filter((q, j) => j !== i && pointInPath(p.pts[0].x, p.pts[0].y, q.pts)).length;
    area += (depth % 2 ? -1 : 1) * Math.abs(pathArea(p.pts));
  });
  for (const p of paths) for (let i = 1; i < p.pts.length; i++) perim += Math.hypot(p.pts[i].x - p.pts[i - 1].x, p.pts[i].y - p.pts[i - 1].y);
  return Math.max(0, area) + (perim * gapPx) / 4;
}

function openDuplicateDialog() {
  const sel = selectedShapes();
  if (!sel.length) { log(t("dup.selectFirst")); return; }
  const o = loadNestOptions();

  document.getElementById("dup-dialog-overlay")?.remove();
  const ov = document.createElement("div");
  ov.id = "dup-dialog-overlay";
  ov.style.cssText = "position:fixed;inset:0;z-index:5000;background:rgba(0,0,0,0.6);display:flex;align-items:center;justify-content:center;";
  const row = "display:flex;justify-content:space-between;align-items:center;gap:10px;font-size:0.85rem;";
  ov.innerHTML = `
    <div style="background:var(--bg-panel);border:1px solid var(--border-color);border-radius:12px;padding:18px;width:360px;color:var(--text-main);display:flex;flex-direction:column;gap:10px;font-family:var(--font-ui);">
      <h3 style="margin:0;font-size:1rem;">⧉ ${t("dup.title")}</h3>
      <div style="font-size:0.8rem;color:var(--text-muted);">${t("dup.scope", { n: sel.length })}</div>
      <label style="${row}"><span><input type="radio" name="dup-mode" value="count" checked> ${t("dup.count")}</span>
        <input id="dup-count" type="number" value="1" min="1" max="999" step="1" style="width:90px;"></label>
      <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;"><input type="radio" name="dup-mode" value="fill"> ${t("dup.fill")}</label>
      <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;" title="${esc(t("dup.linkedHint"))}"><input id="dup-linked" type="checkbox"${dupLinked() ? " checked" : ""}> ${t("dup.linked")}</label>
      <label style="display:flex;gap:6px;align-items:center;font-size:0.85rem;"><input id="dup-nest" type="checkbox" checked> ${t("dup.nest")}</label>
      <div id="dup-nest-opts" style="display:flex;flex-direction:column;gap:8px;padding-left:22px;">
        <label style="${row}">${t("nest.gap")}
          <input id="dup-gap" type="number" value="${o.gapMm}" min="0" step="0.5" style="width:90px;"></label>
        <label style="${row}">${t("nest.margin")}
          <input id="dup-margin" type="number" value="${o.marginMm}" min="0" step="0.5" style="width:90px;"></label>
        <div style="font-size:0.78rem;color:var(--text-muted);">${t("dup.nestHint")}</div>
      </div>
      <div style="display:flex;gap:8px;">
        <button id="dup-cancel" class="btn-secondary" style="flex:1;">${t("dlg.cancel")}</button>
        <button id="dup-ok" class="btn-primary" style="flex:2;">✔ ${t("dup.run")}</button>
      </div>
    </div>`;
  document.body.appendChild(ov);
  const $ = <T extends HTMLElement>(q: string) => ov.querySelector(q) as T;
  const mode = () => (ov.querySelector('input[name="dup-mode"]:checked') as HTMLInputElement).value;
  // „Bett voll“ geht nur mit Verschachteln
  const sync = () => {
    const fill = mode() === "fill";
    if (fill) $<HTMLInputElement>("#dup-nest").checked = true;
    $<HTMLInputElement>("#dup-nest").disabled = fill;
    $<HTMLInputElement>("#dup-count").disabled = fill;
    $<HTMLElement>("#dup-nest-opts").style.opacity = $<HTMLInputElement>("#dup-nest").checked ? "1" : "0.4";
  };
  ov.querySelectorAll("input").forEach(i => i.addEventListener("change", sync));
  $<HTMLInputElement>("#dup-count").addEventListener("focus", () => { ($<HTMLInputElement>('input[value="count"]')).checked = true; sync(); });
  sync();
  const close = () => ov.remove();
  ov.addEventListener("keydown", e => { e.stopPropagation(); if (e.key === "Escape") close(); if (e.key === "Enter") $<HTMLElement>("#dup-ok").click(); });
  ov.addEventListener("mousedown", e => { if (e.target === ov) close(); });
  $<HTMLElement>("#dup-cancel").onclick = close;
  $<HTMLElement>("#dup-ok").onclick = () => {
    const num = (id: string) => Math.max(0, parseFloat($<HTMLInputElement>(id).value) || 0);
    const fill = mode() === "fill";
    const nest = $<HTMLInputElement>("#dup-nest").checked;
    const linked = $<HTMLInputElement>("#dup-linked").checked;
    try { localStorage.setItem(DUP_LINKED_KEY, linked ? "1" : "0"); } catch { /* egal */ }
    const opts: NestOptions = { ...loadNestOptions(), gapMm: num("#dup-gap"), marginMm: num("#dup-margin") };
    close();
    if (nest) { try { localStorage.setItem(NEST_KEY, JSON.stringify(opts)); } catch { /* egal */ } }
    void duplicateMany(linked ? prepareLinkSources(sel) : sel, fill, Math.min(999, Math.max(1, Math.round(num("#dup-count")))), nest, opts, linked);
  };
  setTimeout(() => $<HTMLInputElement>("#dup-count").select(), 0);
}

const DUP_LINKED_KEY = "cnc_craft_dup_linked";
function dupLinked(): boolean { try { return localStorage.getItem(DUP_LINKED_KEY) === "1"; } catch { return false; } }

async function duplicateMany(sel: any[], fill: boolean, count: number, nest: boolean, opts: NestOptions, linked = false) {
  const st = app();
  let want = count;
  if (fill) {
    // Obergrenze schätzen: freie Fläche ÷ Fläche eines Satzes (zu viele Kopien werden danach wieder entfernt)
    const bed = bedSizeMm();
    const m = 2 * opts.marginMm;
    const free = Math.max(0, bed.w - m) * Math.max(0, bed.h - m) * MM_TO_PIXEL * MM_TO_PIXEL;
    const one = occupiedArea(sel, opts.gapMm * MM_TO_PIXEL);
    want = Math.min(999, one > 0 ? Math.floor(free / one) : 999);
  }
  const sets: any[][] = [sel];
  for (let i = 1; i <= want; i++) sets.push(makeCopies(sel, nest ? 0 : 5 * MM_TO_PIXEL * i, linked));
  const copies = sets.slice(1).flat();
  st.shapes = [...st.shapes, ...copies];

  let made = want;
  if (nest && copies.length) {
    const r = await nestShapesAsync(opts, undefined, sets);
    // Kopien, die nicht mehr aufs Bett passen, wieder weg (die Originale bleiben immer)
    const failed = new Set(r.failedIds);
    const gone = copies.filter(c => failed.has(c.id));
    if (gone.length) {
      const goneIds = new Set(gone.map(c => c.id));
      st.shapes = st.shapes.filter((s: any) => !goneIds.has(s.id));
      made = Math.max(0, Math.round(want - gone.length / sel.length));
    }
  }
  const kept = new Set(st.shapes.map((s: any) => s.id));
  st.selectedShapeIds = [...sel.map(s => s.id), ...copies.map(c => c.id).filter(id => kept.has(id))];
  if (!made) log(t("dup.none"));
  else if (fill) log(t("dup.full", { n: made }));
  else if (made < count) log(t("dup.partial", { n: made, want: count }));
  else log(t("dup.done", { n: made }));
  if (made && linked) log(t("link.made", { n: made }));
  done();
  checkpoint();
}

/** Ist etwas zum Einfügen da? (Rechtsklick-Menü) */
export function hasClipboard(): boolean {
  return clipboard.length > 0;
}

function reorder(front: boolean) {
  const st = app();
  const ids = new Set(st.selectedShapeIds);
  if (!ids.size) return;
  const sel = st.shapes.filter((s: any) => ids.has(s.id));
  const rest = st.shapes.filter((s: any) => !ids.has(s.id));
  st.shapes = front ? [...rest, ...sel] : [...sel, ...rest];
  done();
}

// =====================================================================
// INITIALISIERUNG: Knöpfe + Tastatur
// =====================================================================

export function initCommands(canvas: HTMLCanvasElement, redraw: () => void, appendToConsole: (t: string) => void) {
  canvasEl = canvas;
  redrawFn = redraw;
  log = appendToConsole;
  initCanvasMenu(redraw, appendToConsole);
  initLinks(appendToConsole);
  initEditTools(canvas, redraw, appendToConsole);
  initTextOnPath(redraw, appendToConsole);
  setTrimLog(appendToConsole);
  initCmdLine(redraw);

  // „Stege setzen“ im Panel (Fräs-Parameter) schaltet das Werkzeug ein
  document.getElementById("btn-tab-tool")?.addEventListener("click", () => setTool("tab"));

  // Alle Knöpfe mit data-cmd="..." verbinden
  document.querySelectorAll<HTMLElement>("[data-cmd]").forEach(btn => {
    const name = btn.dataset.cmd!;
    if (!commands[name]) return;
    btn.addEventListener("click", () => { commands[name](); checkpoint(); });
  });

  // Nach dem Klick auf einen Knopf den Fokus entfernen, sonst löst die Leertaste ihn erneut aus
  document.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement)?.closest?.("button");
    if (btn) (btn as HTMLButtonElement).blur();
  });

  window.addEventListener("keydown", (e: KeyboardEvent) => {
    const target = e.target as HTMLElement;
    const typing = target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable);
    if (typing) return;
    if (document.querySelector(".dlg-overlay")) return; // offenes Fenster: keine Kürzel für die Zeichnung dahinter
    if (document.querySelector("#text-dialog-overlay, #stl-dialog-overlay, #offset-dialog-overlay, #nest-dialog-overlay, #dup-dialog-overlay, #box-dialog-overlay, #mandala-dialog-overlay, #bird-dialog-overlay, #orn-dialog-overlay, #lt-dialog-overlay, #puzzle-dialog-overlay, #wt-dialog-overlay, #sbox-dialog-overlay, #slot-dialog-overlay, #face-overlay, #fillet-dialog-overlay, #pattern-dialog-overlay, #eng-dialog-overlay, #imguse-overlay, #tool-dialog-overlay, #stock-dialog-overlay")) return;
    // Nur reagieren, wenn der CAM-Tab sichtbar ist
    const camTab = document.getElementById("tab-cam");
    if (camTab && !camTab.classList.contains("active")) return;

    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();

    if (e.key === " ") {
      if (!live.spaceDown) { live.spaceDown = true; updateCursor(); }
      e.preventDefault();
      return;
    }
    if (onToolKey(e)) { e.preventDefault(); return; }

    let handled = true;
    if (ctrl && key === "z" && !e.shiftKey) commands.undo();
    else if (ctrl && (key === "y" || (key === "z" && e.shiftKey))) commands.redo();
    else if (ctrl && key === "c") commands.copy();
    else if (ctrl && key === "x") commands.cut();
    else if (ctrl && key === "v") commands.paste();
    else if (ctrl && e.altKey && e.code === "KeyD") commands.duplicateLinked();
    else if (ctrl && key === "d") commands.duplicate();
    else if (ctrl && key === "a") commands.selectAll();
    else if (ctrl && key === "g") commands.group();
    else if (ctrl && key === "u" && e.shiftKey) commands.splitParts();
    else if (ctrl && key === "u") commands.ungroup();
    else if (ctrl && key === "i") commands.importFile();
    else if (ctrl && key === "e") commands.exportVector();
    else if (ctrl && key === "o") commands.openProject();
    else if (ctrl && key === "s") (e.shiftKey ? commands.saveProjectAs : commands.saveProject)();
    else if (!ctrl && (e.key === "Delete" || e.key === "Backspace")) commands.delete();
    else if (!ctrl && e.key.startsWith("Arrow")) nudge(e);
    else if (!ctrl && !e.altKey && key === "f") zoomFit();
    else if (!ctrl && !e.altKey && e.key === "Enter") openCmdLine(); // Enter ohne laufende Zeichnung: Befehlszeile
    else if (e.key === "F8") toggleOrtho();
    else if (!ctrl && !e.altKey && TOOL_KEYS[key]) setTool(TOOL_KEYS[key]);
    else handled = false;

    if (handled) e.preventDefault();
  });

  window.addEventListener("keyup", (e: KeyboardEvent) => {
    if (e.key === " " && live.spaceDown) { live.spaceDown = false; updateCursor(); }
  });
}

function nudge(e: KeyboardEvent) {
  const sel = selectedShapes();
  if (!sel.length) return;
  const stepMm = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
  const d = stepMm * MM_TO_PIXEL;
  const dx = e.key === "ArrowLeft" ? -d : e.key === "ArrowRight" ? d : 0;
  const dy = e.key === "ArrowDown" ? -d : e.key === "ArrowUp" ? d : 0;
  sel.forEach(s => translateShape(s, dx, dy));
  done();
}
