/**
 * SPERRZONE: Gewählte Rechtecke/Kreise werden zu Sperrzonen (nicht gefräst, im G-Code umfahren per Z) – oder wieder normal.
 * Bleiben Formen in der Zeichnung: Zeichnen, Verschieben, Speichern und Rückgängig laufen wie bei allen Formen.
 * Ablauf: src-ui/keeph.rs, Fenster: src-ui/keepw.rs.
 */
import { t } from "../i18n/i18n";
import { state } from "../main";
import { isKeepOut, keepValues, KEEP_HEIGHT, KEEP_MARGIN } from "../keepOut";
import { isClosedShape } from "../shapeTransform";
import { loadRustUi } from "../rustUi";

export async function openKeepOutDialog(log: (s: string) => void, onChange: () => void) {
  await (await loadRustUi())!.keepout_open({ t, state, isKeepOut, keepValues, KEEP_HEIGHT, KEEP_MARGIN, isClosedShape }, log, onChange);
}
