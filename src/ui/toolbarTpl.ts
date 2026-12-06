/**
 * WERKZEUGLEISTEN (links die Zeichenwerkzeuge, oben über der Zeichenfläche die Befehle) als HTML – ohne Fenster, damit
 * es auch in Tests läuft. Gebaut in Rust (src-wasm/panels.rs, Befehl ui_panel, über PANELS_TS in panelTpl.ts);
 * die Fassungen hier sind die bisherigen (vorher in camPanel.ts und flyout.ts) und springen ein, wenn Rust nicht antwortet.
 *
 * Der Gruppen-Knopf einer Werkzeug-Gruppe zeigt das zuletzt benutzte Werkzeug (flyout.ts merkt es sich): dafür gibt es
 * je Werkzeug eine kleine Vorlage „flyBtn.<Gruppe>.<Werkzeug>“, die die Leiste als Teil {s:fly.<Gruppe>} bekommt.
 * Die Material-Liste (s.matOpts) baut materialView.ts. Alles Binden bleibt in camPanel.ts, flyout.ts, toolsHandler.ts.
 */
import { escapeAttr, escapeHtml } from "../i18n/htmlEsc.ts";
import { icon } from "./icons.ts";

type Tr = (key: string) => string;
type S = Record<string, string>;
export type FlyItem = [id: string, ico: string, tipKey: string];

const h = (tr: Tr) => ({
  T: (key: string) => `<span data-i18n="${key}">${escapeHtml(tr(key))}</span>`,
  tip: (key: string) => `data-i18n-tip="${key}" data-tip="${escapeAttr(tr(key))}"`,
});

/** Werkzeug-Gruppen der linken Leiste (Reihenfolge = Liste beim Aufklappen, erstes = Standard) */
export const FLY_TOOLS: Record<string, FlyItem[]> = {
  shapes: [["line", "line", "tip.tool.line"], ["rect", "rect", "tip.tool.rect"], ["circle", "circle", "tip.tool.circle"], ["ellipse", "ellipse", "tip.tool.ellipse"],
    ["polygon", "polygon", "tip.tool.polygon"], ["star", "star", "tip.tool.star"], ["slot", "slot", "tip.tool.slot"], ["ring", "ring", "tip.tool.ring"],
    ["arc", "arc", "tip.tool.arc"], ["arcCenter", "arcCenter", "tip.tool.arcCenter"]],
  curves: [["pen", "pen", "tip.tool.pen"], ["node", "node", "tip.tool.node"], ["trim", "trim", "tip.tool.trim"], ["extend", "extend", "tip.tool.extend"], ["corner", "corner", "tip.tool.corner"]],
  measure: [["measure", "measure", "tip.tool.measure"], ["dim", "dim", "tip.tool.dim"], ["lineDim", "lineDim", "tip.tool.lineDim"], ["constrain", "constrain", "tip.tool.constrain"]],
};

/** Knopf einer Werkzeug-Gruppe mit dem gewählten Werkzeug */
function flyBtn(tr: Tr, group: string, cur: FlyItem, size = 20): string {
  const { tip } = h(tr);
  return `<button class="btn-tool-icon fly-btn" data-tool="${cur[0]}" data-fly-btn ${tip("fly." + group)}>${icon(cur[1], size)}<i class="fly-tri"></i></button>`;
}

/** Gruppe mit Zeichen-Werkzeugen (data-tool); der Knopf kommt fertig aus s["fly.<Gruppe>"] */
function flyTools(tr: Tr, s: S, group: string): string {
  const { tip } = h(tr);
  return `<div class="fly fly-left" data-fly="${group}">
    ${s["fly." + group]}
    <div class="fly-menu">${FLY_TOOLS[group].map(([id, ico, k]) =>
      `<button class="btn-tool-icon fly-item" data-tool="${id}" data-ico="${ico}" ${tip(k)}><span class="fly-chip">${icon(ico, 18)}</span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>`).join("")}</div>
  </div>`;
}

/** Gruppe mit Befehlen (data-cmd); side = wohin die Liste aufklappt */
function flyCmds(tr: Tr, group: string, ico: string, items: FlyItem[], side: "down" | "left" = "down", size = 18, more: { label?: string; extra?: string } = {}): string {
  const { tip } = h(tr);
  const btnCls = side === "left" ? "btn-tool-icon" : "btn-cmd";
  return `<div class="fly fly-${side}" data-fly="${group}">
    <button class="${btnCls} fly-btn${more.label ? " fly-btn-text" : ""}" data-fly-btn ${tip("fly." + group)}>${icon(ico, size)}${more.label || ""}<i class="fly-tri"></i></button>
    <div class="fly-menu">${items.map(([id, i, k]) =>
      `<button class="btn-cmd fly-item" data-cmd="${id}" ${tip(k)}><span class="fly-chip">${icon(i, 18)}</span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>`).join("")}${more.extra || ""}</div>
  </div>`;
}

/** Große Befehls-Gruppe als Tafel: Spalten mit Überschrift (fly.grp.<Spalte>) */
function flyGroups(tr: Tr, group: string, ico: string, cols: [string, FlyItem[]][], size = 20, side: "down" | "left" = "left"): string {
  const { tip } = h(tr);
  const btnCls = side === "left" ? "btn-tool-icon" : "btn-cmd";
  return `<div class="fly fly-${side}" data-fly="${group}">
    <button class="${btnCls} fly-btn" data-fly-btn ${tip("fly." + group)}>${icon(ico, size)}<i class="fly-tri"></i></button>
    <div class="fly-menu fly-board">${cols.map(([col, items]) => `<div class="fly-col fly-col-${col}">
      <div class="fly-col-head" data-grp="${col}">${tr("fly.grp." + col)}</div>
      ${items.map(([id, i, k]) => `<button class="btn-cmd fly-item" data-cmd="${id}" ${tip(k)}><span class="fly-chip">${icon(i, 20)}</span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>`).join("")}
    </div>`).join("")}</div>
  </div>`;
}

/** Linke Werkzeugleiste; s: fly.shapes, fly.curves, fly.measure (Gruppen-Knöpfe) */
function leftBar(tr: Tr, s: S): string {
  const { tip } = h(tr);
  const tool = (id: string, ico: string, tipKey: string, active = false) =>
    `<button id="tool-${id}" data-tool="${id}" class="btn-tool-icon${active ? " active" : ""}" ${tip(tipKey)}>${icon(ico, 20)}</button>`;
  /** Knopf in der linken Leiste, der den gleichnamigen Knopf "btn-…" im rechten Panel auslöst */
  const action = (id: string, ico: string, tipKey: string) =>
    `<button data-click="btn-${id}" class="btn-tool-icon btn-strip-action" ${tip(tipKey)}>${icon(ico, 20)}</button>`;
  return `
    ${tool("select", "select", "tip.tool.select", true)}
    ${tool("pan", "pan", "tip.tool.pan")}
    <div class="strip-sep"></div>
    ${flyTools(tr, s, "shapes")}
    ${tool("text", "text", "tip.tool.text")}
    ${flyTools(tr, s, "curves")}
    ${flyTools(tr, s, "measure")}
    <div class="strip-sep"></div>
    ${flyGroups(tr, "generators", "boxgen", [
      ["boxes", [["boxgen", "boxgen", "tip.cmd.boxgen"], ["shapeBox", "shapeBox", "tip.cmd.shapeBox"], ["foldBox", "foldBox", "tip.cmd.foldBox"], ["birdhouse", "birdhouse", "tip.cmd.birdhouse"],
        ["candyHolder", "candyHolder", "tip.cmd.candyHolder"], ["shelf", "shelf", "tip.cmd.shelf"], ["divider", "divider", "tip.cmd.divider"]]],
      ["deco", [["nameGen", "nameGen", "tip.cmd.nameGen"], ["ornament", "ornament", "tip.cmd.ornament"], ["family", "family", "tip.cmd.family"], ["letterTopper", "letterTopper", "tip.cmd.letterTopper"],
        ["wordTiles", "wordTiles", "tip.cmd.wordTiles"], ["birth", "birth", "tip.cmd.birth"], ["shadowBox", "shadowBox", "tip.cmd.shadowBox"], ["slotOrnament", "slotOrnament", "tip.cmd.slotOrnament"],
        ["mandala", "mandala", "tip.cmd.mandala"], ["puzzle", "puzzle", "tip.cmd.puzzle"], ["keychain", "keychain", "tip.cmd.keychain"], ["frame", "frame", "tip.cmd.frame"]]],
      ["tech", [["gear", "gear", "tip.cmd.gear"], ["hinge", "hinge", "tip.cmd.hinge"], ["joint", "joint", "tip.cmd.joint"], ["scale", "scale", "tip.cmd.scale"], ["vent", "vent", "tip.cmd.vent"], ["qrCode", "qrCode", "tip.cmd.qrCode"], ["label", "label", "tip.cmd.label"]]]
    ], 20)}
    ${flyGroups(tr, "extras", "extras", [
      ["prep", [["nest", "nest", "tip.cmd.nest"], ["surface", "surface", "tip.cmd.surface"], ["shapeLib", "shapeLib", "tip.cmd.shapeLib"], ["serial", "serial", "tip.cmd.serial"], ["nodeGraph", "nodeGraph", "tip.cmd.nodeGraph"], ["printCut", "printCut", "tip.cmd.printCut"], ["fontTest", "fontTest", "tip.cmd.fontTest"]]],
      ["ornate", [["texture", "texture", "tip.cmd.texture"], ["ridge", "ridge", "tip.cmd.ridge"], ["moulding", "moulding", "tip.cmd.moulding"]]],
      ["check", [["materialTest", "materialTest", "tip.cmd.materialTest"], ["testCard", "testCard", "tip.cmd.testCard"], ["view3d", "view3d", "tip.cmd.view3d"], ["stlExport", "stlExport", "tip.cmd.stlExport"]]]
    ], 20)}
    <div class="strip-sep strip-push"></div>
    ${action("to-machine", "gcode", "rp.toMachineTip")}
    ${action("save-gcode", "gcodeSave", "rp.saveGcodeTip")}
    ${action("simulate", "simulate", "rp.simulateTip")}
    ${action("cost", "cost", "cost.tip")}
  `;
}

/** Knopf „frei platzieren“ (stockPanel.ts) */
function placeButton(tr: Tr): string {
  const { tip } = h(tr);
  return `<button id="btn-place-free" class="btn-cmd" ${tip("stock.placeTip")}>${icon("placeFree")}</button>`;
}

/** Werkzeugleiste über der Zeichenfläche; s: matOpts (Material-Liste aus materialView.ts) */
function editorBar(tr: Tr, s: S): string {
  const { T, tip } = h(tr);
  const cmd = (id: string, ico: string, tipKey: string) =>
    `<button data-cmd="${id}" class="btn-cmd" ${tip(tipKey)}>${icon(ico)}</button>`;
  return `
    <div class="tb-group">
      ${flyCmds(tr, "file", "open", [["importFile", "import", "tip.cmd.importFile"], ["reimport", "reimport", "tip.cmd.reimport"], ["openProject", "open", "tip.cmd.openProject"], ["recentProjects", "recent", "tip.cmd.recentProjects"],
        ["saveProject", "save", "tip.cmd.saveProject"], ["exportVector", "export", "tip.cmd.exportVector"]], "down", 18, {
        label: T("fly.fileLabel"),
        extra: `<div class="fly-sep"></div><button id="btn-clear-canvas" class="btn-cmd fly-item fly-danger" ${tip("tip.clearAll")}><span class="fly-chip">${icon("clear", 18)}</span><span class="fly-lbl"></span><kbd class="fly-kbd"></kbd></button>`
      })}
      <button id="btn-cmd-search" class="btn-cmd" ${tip("tip.cmdSearch")}>${icon("search")}</button>
      ${cmd("cmdLine", "console", "tip.cmd.cmdLine")}
    </div>
    <div class="tb-group">
      ${cmd("undo", "undo", "tip.cmd.undo")}
      ${cmd("redo", "redo", "tip.cmd.redo")}
    </div>
    <div class="tb-group">
      ${cmd("copy", "copy", "tip.cmd.copy")}
      ${cmd("paste", "paste", "tip.cmd.paste")}
      ${cmd("duplicateDialog", "duplicate", "tip.cmd.duplicateDialog")}
      ${cmd("delete", "delete", "tip.cmd.delete")}
      ${cmd("selectAll", "selectAll", "tip.cmd.selectAll")}
      ${flyCmds(tr, "selectSim", "selectSim", [["selectOpen", "selectOpen", "tip.cmd.selectOpen"], ["selectSameLayer", "layers", "tip.cmd.selectSameLayer"], ["selectSameSize", "selectSameSize", "tip.cmd.selectSameSize"]])}
    </div>
    <div class="tb-group">
      ${cmd("group", "group", "tip.cmd.group")}
      ${cmd("ungroup", "ungroup", "tip.cmd.ungroup")}
    </div>
    <div class="tb-group">
      ${flyCmds(tr, "combine", "boolUnion", [["boolUnion", "boolUnion", "tip.cmd.boolUnion"], ["boolSubtract", "boolSubtract", "tip.cmd.boolSubtract"],
        ["boolIntersect", "boolIntersect", "tip.cmd.boolIntersect"], ["splitByLine", "splitByLine", "tip.cmd.splitByLine"], ["weldScore", "weldScore", "tip.cmd.weldScore"]])}
      ${flyGroups(tr, "edit", "offset", [
        ["outline", [["offset", "offset", "tip.cmd.offset"], ["fillet", "fillet", "tip.cmd.fillet"], ["heal", "heal", "tip.cmd.heal"], ["thickness", "thickness", "tip.cmd.thickness"], ["dogbone", "dogbone", "tip.cmd.dogbone"], ["centerFix", "centerFix", "tip.cmd.centerFix"]]],
        ["parts", [["array", "array", "tip.cmd.array"], ["copiesOnPath", "copiesOnPath", "tip.cmd.copiesOnPath"], ["patternFill", "patternFill", "tip.cmd.patternFill"], ["tiles", "tiles", "tip.cmd.tiles"], ["seamSplit", "seamSplit", "tip.cmd.seamSplit"], ["longBoard", "longBoard", "tip.cmd.longBoard"], ["splitParts", "splitParts", "tip.cmd.splitParts"], ["relief", "relief", "tip.cmd.relief"], ["keepOut", "keepOut", "tip.cmd.keepOut"]]],
        ["paths", [["joinLines", "joinLines", "tip.cmd.joinLines"], ["explode", "explode", "tip.cmd.explode"], ["textOnPath", "textOnPath", "tip.cmd.textOnPath"], ["simplify", "simplify", "tip.cmd.simplify"], ["perforate", "perforate", "tip.cmd.perforate"], ["stencilBridge", "stencilBridge", "tip.cmd.stencilBridge"], ["dedupe", "dedupe", "tip.cmd.dedupe"], ["cutStart", "cutStart", "tip.cmd.cutStart"], ["reverseDir", "reverseDir", "tip.cmd.reverseDir"]]]
      ], 18, "down")}
      ${flyCmds(tr, "image", "imageMask", [["imageMask", "imageMask", "tip.cmd.imageMask"], ["imageSplit", "imageSplit", "tip.cmd.imageSplit"], ["toImage", "toImage", "tip.cmd.toImage"]])}
      ${flyCmds(tr, "transform", "rotateLeft", [["rotateLeft", "rotateLeft", "tip.cmd.rotateLeft"], ["rotateRight", "rotateRight", "tip.cmd.rotateRight"],
        ["mirrorH", "mirrorH", "tip.cmd.mirrorH"], ["mirrorV", "mirrorV", "tip.cmd.mirrorV"], ["shear", "shear", "tip.cmd.shear"],
        ["scaleRef", "scaleRef", "tip.cmd.scaleRef"], ["stretch", "stretch", "tip.cmd.stretch"]])}
      ${flyCmds(tr, "align", "alignCenterH", [["alignLeft", "alignLeft", "tip.cmd.alignLeft"], ["alignCenterH", "alignCenterH", "tip.cmd.alignCenterH"],
        ["alignRight", "alignRight", "tip.cmd.alignRight"], ["alignTop", "alignTop", "tip.cmd.alignTop"], ["alignCenterV", "alignCenterV", "tip.cmd.alignCenterV"],
        ["alignBottom", "alignBottom", "tip.cmd.alignBottom"], ["distributeH", "distributeH", "tip.cmd.distributeH"], ["distributeV", "distributeV", "tip.cmd.distributeV"]])}
    </div>
    <div class="tb-group">
      ${cmd("zoomFit", "zoomFit", "tip.cmd.zoomFit")}
      <button id="btn-design3d" type="button" class="btn-cmd btn-d3 not-lathe" ${tip("d3.tip")}>3D</button>
      ${cmd("extrude", "extrude3d", "tip.cmd.extrude")}
      ${placeButton(tr)}
    </div>
    <div class="tb-group tb-options">
      <label class="tb-opt" ${tip("tip.material")}>🪵
        <select id="opt-material" class="tb-sel">
          <option value="off">${T("mat3d.off")}</option>
          ${s.matOpts}
        </select></label>
      <label class="tb-opt" ${tip("tip.showTools")}>
        <input type="checkbox" id="opt-show-tools">${icon("endmill", 16)}</label>
      <label class="tb-opt" ${tip("tip.rust2d")}>
        <input type="checkbox" id="opt-rust2d"><span class="tb-lbl">Rust</span></label>
      <label class="tb-opt" ${tip("tip.snapObjects")}>
        <input type="checkbox" id="opt-snap-objects">${icon("magnet", 16)}</label>
      <label class="tb-opt" ${tip("tip.ortho")}>
        <input type="checkbox" id="opt-ortho"><span class="tb-lbl">90°</span></label>
      <label class="tb-opt" ${tip("tip.snapGrid")}>
        <input type="checkbox" id="opt-snap-grid">${icon("grid", 16)}
        <input type="number" id="opt-grid-step" data-unit="mm" min="0.1" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="rect" ${tip("tip.rectRadius")}>
        ${icon("rect", 16)}<span class="tb-lbl">R</span><input type="number" id="opt-rect-radius" data-unit="mm" min="0" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="star" ${tip("tip.starTips")}>
        ${icon("star", 16)}<input type="number" id="opt-star-tips" min="3" max="100" step="1" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="star" ${tip("tip.starInner")}>
        <span class="tb-lbl">%</span><input type="number" id="opt-star-inner" min="5" max="95" step="5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="ring" ${tip("tip.ringWall")}>
        ${icon("ring", 16)}<input type="number" id="opt-ring-wall" data-unit="mm" min="0.01" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="corner" ${tip("tip.cornerSize")}>
        ${icon("corner", 16)}<span class="tb-lbl">R</span><input type="number" id="opt-corner-size" data-unit="mm" min="0.01" step="0.5" class="tb-num"></label>
      <label class="tb-opt tb-opt-tool" data-for="corner" ${tip("tip.cornerChamfer")}>
        <input type="checkbox" id="opt-corner-chamfer"><span class="tb-lbl">${T("corner.chamferShort")}</span></label>
      <label class="tb-opt tb-opt-tool" data-for="constrain" ${tip("tip.conKind")}>
        ${icon("constrain", 16)}<select id="opt-con-kind" class="tb-sel">
          ${["h", "v", "par", "perp", "eq", "len", "ang", "coin", "on", "fix", "tan", "conc"].map(k => `<option value="${k}">${T("con.k." + k)}</option>`).join("")}
        </select></label>
      <label class="tb-opt tb-opt-tool" data-for="polygon" ${tip("tip.polySides")}>
        ${icon("polygon", 16)}<input type="number" id="opt-poly-sides" min="3" max="100" step="1" class="tb-num"></label>
    </div>
  `;
}

/** je Werkzeug einer Gruppe eine Knopf-Vorlage: flyBtn.<Gruppe>.<Werkzeug> */
const FLY_BTNS: Record<string, (tr: Tr) => string> = {};
for (const [g, items] of Object.entries(FLY_TOOLS)) for (const it of items) FLY_BTNS[`flyBtn.${g}.${it[0]}`] = tr => flyBtn(tr, g, it);

export const TOOLBAR_TS: Record<string, (tr: Tr, s: S) => string> = { leftBar, editorBar, placeButton, ...FLY_BTNS };
