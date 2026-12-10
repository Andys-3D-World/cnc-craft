/**
 * REITER „BIBLIOTHEK“ für die Drehbank: Drehmeißel, Stechstähle und Bohrer.
 * Ablauf und Werkzeugbild: src-ui/latlibh.rs, gezeichnet in src-ui/lathelib.rs. Die Werkzeugliste bleibt in lathe/latheJob.ts.
 */
import { t, keysWithPrefix } from "../i18n/i18n";
import { loadRustUi } from "../rustUi";
import { latheSettings, latheTools, setLatheTools } from "../lathe/latheJob";
import { lathePresets } from "../lathe/lathePresets";
import { rpmFor } from "../lathe/turn";
import { toolImageTag } from "../toolRender";

function host() {
  return { t, keysWithPrefix, latheSettings: () => latheSettings, latheTools: () => latheTools, setLatheTools, LATHE_PRESETS: lathePresets(), rpmFor, toolImageTag };
}

export function initLatheLibPage() {
  void loadRustUi().then(ui => ui?.lathe_lib_init(host()));
}
export const rebuildLatheLibPage = () => { void loadRustUi().then(ui => ui?.lathe_lib_render(host())); };
