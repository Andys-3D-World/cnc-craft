/**
 * 3D-ANSICHT: so sieht das Ergebnis aus – ausgeschnittene Teile aus Holz, Acryl … oder die Gravur auf dem
 * runden Teil (Drehachse). Fräse zusätzlich (Standard): „Fräsergebnis“ – Materialabtrag aus dem echten G-Code.
 * Ablauf: src-ui/v3dh.rs, Fenster: src-ui/view3d.rs. Szenen, Fräs-Simulation und 3D-Bild bleiben in view3d/*.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { Viewer3D } from "../view3d/viewer3d";
import { partsScene, cylinderScene, carveScene, cylinderCarveScene, carveAlongY } from "../view3d/scenes";
import { carve } from "../view3d/carveSim";
import { generateGcodeFull } from "../cam";
import { threadMeshes } from "../view3d/threadMesh";
import { materials, MATERIAL_GROUPS, materialView } from "../materialView";
import { rotary } from "../rotary";
import { isLaser, isLathe, isMill, isPlasma } from "../machineMode";

type Mode = "parts" | "cylinder" | "carve" | "cylCarve";

function host() {
  return { t, keysWithPrefix, Viewer3D, partsScene, cylinderScene, carveScene, cylinderCarveScene, carveAlongY, carve, generateGcodeFull,
    threadMeshes, MATERIALS: materials(), MATERIAL_GROUPS, materialView, rotary, isLaser, isLathe, isMill, isPlasma };
}

export function openView3D(want: "auto" | Mode = "auto") {
  void loadRustUi().then(ui => ui?.v3d_open(host(), want));
}
