/**
 * MATERIAL-DATENBANK (Seite „Werkzeuge“ → Werkzeug-Einstellungen → 📚)
 *
 * Tabelle aller Materialien für den Schnittdaten-Rechner: Schnittgeschwindigkeit vc, Zahnvorschub (Faktor × Ø,
 * höchstens fz max) und Zustellung (Faktor × Ø). Eingebaute Materialien kann man ändern und zurücksetzen,
 * eigene anlegen, umbenennen und löschen. Rechts daneben ein Beispiel (6-mm-Fräser, 2 Schneiden, Hartmetall),
 * damit man sieht, was die Werte bedeuten. Daten und Regeln: toolLibrary.ts.
 * Darüber „Meine Fräs-Profile“: feste Werte, die sich in den Fräs-Parametern mit einem Klick anwenden lassen
 * (millProfiles.ts). Formen behalten ihre Kopie – ein geändertes Profil gilt erst nach erneutem Anwenden.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { MATERIALS, materialName, materialEdited, setMaterial, resetMaterial, addMaterial, removeMaterial, calcCutData,
  typeGeom, toolSettings, getTools, getTool, activeTool, toolLabel, toolForShape } from "../toolLibrary";
import { getMillProfiles, addMillProfile, updateMillProfile, removeMillProfile, MillProfile } from "../millProfiles";
import { fmtFeed, fmtLenShort, isInch, unitName } from "../units";

/** Beispiel-Werkzeug für die Spalte „Beispiel“ */
const SAMPLE = { ...typeGeom("endmill"), diameter: 6, flutes: 2, fluteLen: 22, toolMat: "carbide" as const };

/** Beispiel-Spalte: S · F · Zustellung (und ob die Maschinen-Grenzen greifen) */
function example(id: string): string {
  const r = calcCutData(SAMPLE, id);
  // an die Grenzen der Maschine gestoßen (Werkzeug-Einstellungen)? Dann sieht man Änderungen hier kaum
  return `S${r.rpm} · ${isInch() ? fmtFeed(r.feedrate) : "F" + r.feedrate} · ${fmtLenShort(r.stepZ, 2)} ${unitName()}` + (r.limited ? ` (${t("matdb.limited")})` : "");
}

/** Material ändern (Feld „name“ oder Zahl), wie im Fenster */
function setMat(id: string, k: string, v: string) {
  if (k === "name") setMaterial(id, { name: v });
  else setMaterial(id, { [k]: parseFloat(v) });
}

/** Profil ändern: Pflichtwerte leer/ungültig nicht übernehmen; Ø und Eintauchen dürfen leer sein */
function setProf(id: string, k: string, val: string) {
  if (k === "name") updateMillProfile(id, { name: val });
  else if (k === "toolId") {
    const tl = getTool(val);
    updateMillProfile(id, tl ? { toolId: tl.id, diameter: tl.diameter } : { toolId: undefined });
  } else {
    const v = parseFloat(val);
    if (k === "diameter" || k === "plungeFeed") updateMillProfile(id, { [k]: v > 0 ? v : undefined });
    else if (v > 0) updateMillProfile(id, { [k]: v });
  }
}

/** Neues Material: Werte vom gewählten Material übernehmen */
function addMat(): string {
  return addMaterial(t("matdb.newName", { from: materialName(toolSettings.material) }), toolSettings.material);
}

/** Neues Profil: Werte des Werkzeugs der Auswahl (sonst Standard-Werkzeug) als Startpunkt */
function addProf(): MillProfile | null {
  const st = (window as any).cncState;
  const first = st?.shapes?.find((s: any) => st.selectedShapeIds?.includes(s.id));
  const tl = (first ? toolForShape(first) : activeTool) || getTools()[0];
  if (!tl) return null;
  return addMillProfile({ name: t("mprof.newName"), toolId: tl.id, diameter: tl.diameter,
    feedrate: tl.feedrate, rpm: tl.rpm > 0 ? tl.rpm : 12000, stepZ: tl.stepZ, plungeFeed: tl.plungeFeed }) ?? null;
}

export function openMaterialDb() {
  void loadRustUi().then(ui => {
    document.getElementById("matdb-overlay")?.remove();
    const texts = Object.fromEntries([...keysWithPrefix("matdb."), ...keysWithPrefix("mprof."), "unit.rpm", "dlg.close"].map(k => [k, t(k)]));
    const s = (v: number | undefined) => v === undefined ? "" : String(v);
    const host = {
      // alles schon als Text (Feldwerte)
      data: () => JSON.stringify({
        materials: MATERIALS.map(m => ({ id: m.id, custom: !!m.custom, name: m.custom ? (m.name || "") : materialName(m.id),
          edited: materialEdited(m.id), cur: m.id === toolSettings.material,
          vc: String(m.vc), fzK: String(m.fzK), fzMax: String(m.fzMax), ap: String(m.ap), ex: example(m.id) })),
        profiles: getMillProfiles().map(p => ({ id: p.id, name: p.name, toolId: p.toolId ?? "",
          diameter: s(p.diameter), feedrate: s(p.feedrate), rpm: s(p.rpm), stepZ: s(p.stepZ), plungeFeed: s(p.plungeFeed) })),
        tools: getTools().map(tl => ({ id: tl.id, label: toolLabel(tl) })),
      }),
      setMat, resetMat: (id: string) => resetMaterial(id),
      delMat: (id: string) => {
        if (!window.confirm(t("matdb.delConfirm", { name: materialName(id) }))) return false;
        removeMaterial(id); return true;
      },
      addMat,
      setProf,
      delProf: (id: string) => {
        const p = getMillProfiles().find(x => x.id === id);
        if (!p || !window.confirm(t("matdb.delConfirm", { name: p.name }))) return false;
        removeMillProfile(id); return true;
      },
      addProf: () => addProf()?.id ?? null,
    };
    ui!.open_material_db(JSON.stringify(texts), host);
  });
}
